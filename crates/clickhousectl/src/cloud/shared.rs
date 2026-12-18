use crate::cloud::client::{CloudClient, CloudError, Result as CloudResult};
use clickhouse_cloud_api::models::{IpAccessListEntry, ResourceTagsV1};
use std::net::IpAddr;

pub(super) async fn resolve_org_id(client: &CloudClient) -> CloudResult<String> {
    client.resolve_organization_id().await
}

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

/// Parses `IP_OR_CIDR[=DESCRIPTION]` for IPv4 addresses and CIDRs;
/// preserves empty descriptions verbatim.
pub(super) fn parse_ip_access_entry(value: &str) -> CloudResult<IpAccessListEntry> {
    let (source, description) = value
        .split_once('=')
        .map_or((value, None), |(source, description)| {
            (source, Some(description.to_string()))
        });
    let source = source.trim();
    match parse_ip_or_cidr(source) {
        Some(IpAddr::V4(_)) => Ok(IpAccessListEntry {
            source: source.to_string(),
            description,
        }),
        Some(IpAddr::V6(_)) => Err(CloudError::usage(format!(
            "invalid IP allowlist entry '{value}': '{source}' is an IPv6 address; IP allowlists currently only support IPv4 addresses and CIDRs"
        ))),
        None => Err(CloudError::usage(format!(
            "invalid IP allowlist entry '{value}': expected IPv4 address or CIDR (IP_OR_CIDR[=DESCRIPTION])"
        ))),
    }
}

pub(super) fn parse_ip_or_cidr(source: &str) -> Option<IpAddr> {
    let (address, prefix) = match source.split_once('/') {
        Some((address, prefix)) if !prefix.contains('/') => (address, Some(prefix)),
        Some(_) => return None,
        None => (source, None),
    };
    let address = address.parse::<IpAddr>().ok()?;
    if let Some(prefix) = prefix {
        if prefix.is_empty()
            || !prefix.bytes().all(|b| b.is_ascii_digit())
            || (prefix.len() > 1 && prefix.starts_with('0'))
        {
            return None;
        }
        let prefix = prefix.parse::<u8>().ok()?;
        let max_prefix = if address.is_ipv4() { 32 } else { 128 };
        if prefix > max_prefix {
            return None;
        }
    }
    Some(address)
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

/// Checks strict RFC 3339 shape before handing off to `jiff`, which also
/// accepts wider ISO 8601/RFC 9557 forms the Cloud API rejects. Sub-nanosecond
/// fractional digits are truncated rather than rejected.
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

/// Returns the byte offset where the UTC offset starts if the shape is RFC 3339; range checks are left to `jiff`.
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
    fn parse_ip_access_entries_supports_bare_ipv4_cidr_and_descriptions() {
        let values = vec![
            "192.0.2.7".to_string(),
            "10.0.0.0/8=office".to_string(),
            "198.51.100.0/24=\u{6771}\u{4eac} \u{1f5fc}".to_string(),
            "203.0.113.1=".to_string(),
        ];
        let entries = parse_ip_access_entries(&values).unwrap().unwrap();

        assert_eq!(entries[0].source, "192.0.2.7");
        assert!(entries[0].description.is_none());
        assert_eq!(entries[1].source, "10.0.0.0/8");
        assert_eq!(entries[1].description.as_deref(), Some("office"));
        assert_eq!(entries[2].source, "198.51.100.0/24");
        assert_eq!(
            entries[2].description.as_deref(),
            Some("\u{6771}\u{4eac} \u{1f5fc}")
        );
        assert_eq!(entries[3].source, "203.0.113.1");
        assert_eq!(entries[3].description.as_deref(), Some(""));
    }

    #[test]
    fn parse_ip_access_entries_rejects_ipv6_addresses_and_cidrs() {
        for (value, source) in [
            ("2001:db8::/32", "2001:db8::/32"),
            ("2001:db8::1", "2001:db8::1"),
            ("::1", "::1"),
            (" 2001:db8::/32 =office", "2001:db8::/32"),
        ] {
            let error = parse_ip_access_entries(&[value.to_string()]).unwrap_err();
            assert_eq!(error.kind, CloudErrorKind::Usage, "{value}: {error}");
            let message = error.to_string();
            assert!(message.contains(value), "{value}: {message}");
            assert!(message.contains(source), "{value}: {message}");
            assert!(message.contains("IPv6"), "{value}: {message}");
            assert!(message.contains("IPv4"), "{value}: {message}");
        }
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
            "10.0.0.0/08",
            "10.0.0.0/00",
            "10.0.0.0/+8",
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
