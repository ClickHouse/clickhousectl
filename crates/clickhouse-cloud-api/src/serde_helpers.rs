//! Serde helpers used by the model types.

use serde::Deserialize;

use crate::models::{
    ApiResponse, ClickPipePatchPostgresPipeRemoveTableMapping, ClickPipePatchPostgresPipeSettings,
    ClickPipePatchPostgresSource, ClickPipePatchPostgresSourceAuthentication,
    ClickPipePostgresMutualTLS, ClickPipePostgresPipeTableMapping, PLAIN, ServiceEndpoint,
    ServiceEndpointProtocol,
};

/// Deserialize an optional integer from either JSON integer syntax or an
/// integral JSON float such as `200.0`.
pub fn deserialize_optional_integral_i64<'de, D>(deserializer: D) -> Result<Option<i64>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    const MAX_SAFE_FLOAT_INTEGER_EXCLUSIVE: f64 = (1_u64 << f64::MANTISSA_DIGITS) as f64;

    Option::<serde_json::Number>::deserialize(deserializer)?
        .map(|number| {
            if let Some(value) = number.as_i64() {
                return Ok(value);
            }
            if let Some(value) = number.as_u64() {
                return i64::try_from(value).map_err(serde::de::Error::custom);
            }
            if let Some(value) = number.as_f64()
                && value.fract() == 0.0
                && value > -MAX_SAFE_FLOAT_INTEGER_EXCLUSIVE
                && value < MAX_SAFE_FLOAT_INTEGER_EXCLUSIVE
            {
                return Ok(value as i64);
            }
            Err(serde::de::Error::custom(format!(
                "expected an integer-valued i64, got {number}"
            )))
        })
        .transpose()
}

/// Deserialize a flattened `additionalProperties` string map, keeping it
/// tolerant of the rest of the object.
///
/// A flattened field receives every key the named fields did not consume, so
/// an unknown key with a non-string value would otherwise fail the whole
/// response. Such entries are skipped, as unknown fields are elsewhere. An
/// object with no additional string entries yields `None`, keeping
/// "nothing extra was sent" equal to the type's `Default`.
pub fn deserialize_flattened_string_map<'de, D>(
    deserializer: D,
) -> Result<Option<std::collections::BTreeMap<String, String>>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let entries =
        std::collections::BTreeMap::<String, serde_json::Value>::deserialize(deserializer)?;
    let map: std::collections::BTreeMap<String, String> = entries
        .into_iter()
        .filter_map(|(key, value)| match value {
            serde_json::Value::String(value) => Some((key, value)),
            _ => None,
        })
        .collect();
    Ok((!map.is_empty()).then_some(map))
}

/// Deserialize a present field as `Some(value)`, so with `#[serde(default)]`
/// an omitted key stays `None` while an explicit `null` becomes `Some(None)`.
fn deserialize_present<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    T::deserialize(deserializer).map(Some)
}

/// Derived wire form of [`ClickPipePatchPostgresSource`]. Only `mutualTls`
/// differs: `null` there removes the stored client certificate, so it must
/// not collapse into "omitted". Staying derived keeps unknown keys visible to
/// `serde_ignored`-based strict callers.
#[derive(Deserialize)]
pub(crate) struct ClickPipePatchPostgresSourceWire {
    authentication: Option<ClickPipePatchPostgresSourceAuthentication>,
    #[serde(rename = "caCertificate")]
    ca_certificate: Option<String>,
    credentials: Option<PLAIN>,
    database: Option<String>,
    #[serde(rename = "disableTls")]
    disable_tls: Option<bool>,
    host: Option<String>,
    #[serde(rename = "iamRole")]
    iam_role: Option<String>,
    #[serde(
        rename = "mutualTls",
        default,
        deserialize_with = "deserialize_present"
    )]
    mutual_tls: Option<Option<ClickPipePostgresMutualTLS>>,
    port: Option<i64>,
    settings: Option<ClickPipePatchPostgresPipeSettings>,
    #[serde(rename = "skipCertVerification")]
    skip_cert_verification: Option<bool>,
    #[serde(rename = "tableMappingsToAdd")]
    table_mappings_to_add: Option<Vec<ClickPipePostgresPipeTableMapping>>,
    #[serde(rename = "tableMappingsToRemove")]
    table_mappings_to_remove: Option<Vec<ClickPipePatchPostgresPipeRemoveTableMapping>>,
    #[serde(rename = "tableMappingsToResync")]
    table_mappings_to_resync: Option<Vec<ClickPipePostgresPipeTableMapping>>,
    #[serde(rename = "tlsHost")]
    tls_host: Option<String>,
}

impl From<ClickPipePatchPostgresSourceWire> for ClickPipePatchPostgresSource {
    fn from(value: ClickPipePatchPostgresSourceWire) -> Self {
        Self {
            authentication: value.authentication,
            ca_certificate: value.ca_certificate,
            credentials: value.credentials,
            database: value.database,
            disable_tls: value.disable_tls,
            host: value.host,
            iam_role: value.iam_role,
            mutual_tls: value.mutual_tls,
            port: value.port,
            settings: value.settings,
            skip_cert_verification: value.skip_cert_verification,
            table_mappings_to_add: value.table_mappings_to_add,
            table_mappings_to_remove: value.table_mappings_to_remove,
            table_mappings_to_resync: value.table_mappings_to_resync,
            tls_host: value.tls_host,
        }
    }
}

#[derive(Deserialize)]
pub(crate) struct ServiceEndpointWire {
    host: Option<String>,
    #[serde(default, deserialize_with = "deserialize_optional_integral_i64")]
    port: Option<i64>,
    protocol: Option<ServiceEndpointProtocol>,
    username: Option<String>,
}

impl From<ServiceEndpointWire> for ServiceEndpoint {
    fn from(value: ServiceEndpointWire) -> Self {
        Self {
            host: value.host,
            port: value.port,
            protocol: value.protocol,
            username: value.username,
        }
    }
}

#[derive(Deserialize)]
pub(crate) struct ApiResponseWire<T> {
    #[serde(default, deserialize_with = "deserialize_optional_integral_i64")]
    status: Option<i64>,
    #[serde(rename = "requestId")]
    request_id: Option<String>,
    result: Option<T>,
    error: Option<String>,
    limit: Option<i64>,
    #[serde(rename = "totalCount")]
    total_count: Option<i64>,
    #[serde(rename = "nextCursor")]
    next_cursor: Option<String>,
}

impl<T> From<ApiResponseWire<T>> for ApiResponse<T> {
    fn from(value: ApiResponseWire<T>) -> Self {
        Self {
            status: value.status,
            request_id: value.request_id,
            result: value.result,
            error: value.error,
            limit: value.limit,
            total_count: value.total_count,
            next_cursor: value.next_cursor,
        }
    }
}

/// Deserialize a buffered payload into `T`, handing the payload back unchanged
/// if it does not fit `T`.
///
/// Used by the `discriminated_union!` macro in `models.rs` so a union whose
/// discriminator selects a variant the rest of the payload no longer fits
/// degrades to that union's `Unknown(serde_json::Value)` catch-all instead of
/// failing the whole response. Field-level tolerance covers a field the API
/// stops sending; this covers a field whose *shape* the API changes.
pub fn deserialize_or_raw<T>(value: serde_json::Value) -> Result<T, serde_json::Value>
where
    T: serde::de::DeserializeOwned,
{
    match serde_json::from_value(value.clone()) {
        Ok(parsed) => Ok(parsed),
        Err(_) => Err(value),
    }
}
