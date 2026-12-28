use super::config::{load_json_file, load_pg_config_file};
use crate::cloud::client::{CloudClient, CloudError, Result as CloudResult};
use crate::cloud::output::{
    ABSENT, CloudErrorCode, NextStep, cloud_command, eprint_background_change, json_with_next,
    or_absent, yes_no,
};
use crate::cloud::shared::{parse_ip_or_cidr, parse_serde_enum, parse_tags, resolve_org_id};
use crate::cloud::wait::{Completion, Subject, WaitArgs, Waiter};
use clickhouse_cloud_api::models::{
    PgBouncerConfig, PgHaType, PgIdProperty, PgProvider, PgSize, PgStandbyCount, PgStateProperty,
    PgVersion, PostgresIpAccessListEntry, PostgresIpAccessListPatch,
    PostgresIpAccessListRuleReference, PostgresService, PostgresServiceListItem,
    PostgresServicePatchRequest, PostgresServicePostRequest, PostgresServiceSetPassword,
    PostgresServiceSetStateCommand, ResourceTagsV1, ResourceTagsV1Response,
};
use std::path::Path;
use tabled::{Table, Tabled, settings::Style};

fn parse_pg_size(value: &str) -> CloudResult<clickhouse_cloud_api::models::PgSize> {
    serde_json::from_value(serde_json::Value::String(value.to_string()))
        .map_err(|e| CloudError::usage(format!("invalid size '{}': {}", value, e)))
}

/// Parse `IP_OR_CIDR:PORTS[=DESCRIPTION]`. Safe to split on the first `:` because
/// Postgres rules are IPv4-only; a trailing `=` intentionally sends `Some("")`.
pub(super) fn parse_postgres_ip_access_entry(
    value: &str,
) -> Result<PostgresIpAccessListEntry, String> {
    let invalid = || {
        "expected IP_OR_CIDR:PORTS[=DESCRIPTION] with an IPv4 address or CIDR and a port \
         or inclusive range from 1 to 65535 (e.g. 203.0.113.0/24:5432 or 10.0.0.1:5432..6432)"
            .to_string()
    };
    let (rule, description) = value
        .split_once('=')
        .map_or((value, None), |(rule, description)| {
            (rule, Some(description.to_string()))
        });
    let (source, ports) = rule.split_once(':').ok_or_else(invalid)?;
    let source = source.trim();
    if !parse_ip_or_cidr(source).is_some_and(|address| address.is_ipv4()) {
        return Err(invalid());
    }
    let port_range = parse_postgres_port_range(ports).ok_or_else(invalid)?;
    Ok(PostgresIpAccessListEntry {
        description,
        id: None,
        port_range,
        source: source.to_string(),
    })
}

/// Canonicalizes `PORT` or `START..END` (1-65535) so forms like `+5432` or `05432` never reach the wire.
fn parse_postgres_port_range(ports: &str) -> Option<String> {
    let port = |value: &str| {
        if value.is_empty() || !value.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        value.parse::<u16>().ok().filter(|port| *port != 0)
    };
    match ports.split_once("..") {
        Some((start, end)) => {
            let (start, end) = (port(start)?, port(end)?);
            (start <= end).then(|| format!("{start}..{end}"))
        }
        None => port(ports).map(|port| port.to_string()),
    }
}

/// `--ip-allow` rules for create. Omitting both flags omits the field, which
/// allows all addresses; `--block-public-access` sends `[]`, which allows none.
pub(super) fn postgres_create_ip_access_list(
    ip_allow: &[PostgresIpAccessListEntry],
    block_public_access: bool,
) -> Option<Vec<PostgresIpAccessListEntry>> {
    (block_public_access || !ip_allow.is_empty()).then(|| ip_allow.to_vec())
}

fn build_postgres_ip_access_list_patch(
    add: &[PostgresIpAccessListEntry],
    remove: &[String],
) -> Option<PostgresIpAccessListPatch> {
    (!add.is_empty() || !remove.is_empty()).then(|| PostgresIpAccessListPatch {
        add: add.to_vec(),
        remove: remove
            .iter()
            .map(|id| PostgresIpAccessListRuleReference { id: id.clone() })
            .collect(),
    })
}

fn generate_compliant_password() -> String {
    // Prefix "A1" guarantees uppercase and digit presence alongside the lowercase hex UUIDs.
    let u1 = uuid::Uuid::new_v4().simple().to_string();
    let u2 = uuid::Uuid::new_v4().simple().to_string();
    format!("A1{}{}", u1, u2)
}

fn validate_password(pw: &str) -> CloudResult<()> {
    if pw.len() < 12 {
        return Err(CloudError::usage("password must be at least 12 characters"));
    }
    let has_lower = pw.chars().any(|c| c.is_ascii_lowercase());
    let has_upper = pw.chars().any(|c| c.is_ascii_uppercase());
    let has_digit = pw.chars().any(|c| c.is_ascii_digit());
    if !(has_lower && has_upper && has_digit) {
        return Err(CloudError::usage(
            "password must include at least one lowercase, one uppercase, and one digit",
        ));
    }
    Ok(())
}

fn write_pem_file(path: &Path, pem: &str) -> CloudResult<()> {
    use std::io::Write;
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .mode(0o600)
            .open(path)?;
        f.write_all(pem.as_bytes())?;
    }
    #[cfg(not(unix))]
    {
        let mut f = std::fs::File::create(path)?;
        f.write_all(pem.as_bytes())?;
    }
    Ok(())
}

/// Client-side `cloud postgres list --filter KEY=VALUE` predicate, validated at
/// clap parse time so unknown keys fail as usage errors rather than matching everything.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PostgresListFilter {
    State(String),
    Region(String),
    Name(String),
    Provider(String),
    IsPrimary(bool),
}

/// Supported filter keys, matching the API's `--json` wire field names.
const POSTGRES_LIST_FILTER_KEYS: [&str; 5] = ["state", "region", "name", "provider", "isPrimary"];

fn postgres_list_filter_keys() -> String {
    POSTGRES_LIST_FILTER_KEYS.join(", ")
}

pub(super) fn parse_postgres_list_filter(
    raw: &str,
) -> std::result::Result<PostgresListFilter, String> {
    let Some((key, value)) = raw.split_once('=') else {
        return Err(format!(
            "invalid filter '{raw}': expected KEY=VALUE, where KEY is one of {}",
            postgres_list_filter_keys()
        ));
    };
    let key = key.trim();
    let value = value.trim();
    let canonical = POSTGRES_LIST_FILTER_KEYS
        .into_iter()
        .find(|candidate| candidate.eq_ignore_ascii_case(key))
        .ok_or_else(|| {
            format!(
                "unknown filter key '{key}': expected one of {}",
                postgres_list_filter_keys()
            )
        })?;
    if value.is_empty() {
        return Err(format!(
            "filter '{canonical}' requires a value: expected {canonical}=VALUE"
        ));
    }
    Ok(match canonical {
        "state" => PostgresListFilter::State(value.to_string()),
        "region" => PostgresListFilter::Region(value.to_string()),
        "name" => PostgresListFilter::Name(value.to_string()),
        "provider" => PostgresListFilter::Provider(value.to_string()),
        "isPrimary" => PostgresListFilter::IsPrimary(parse_filter_bool(canonical, value)?),
        other => unreachable!("unhandled filter key '{other}'"),
    })
}

/// `yes`/`no` are accepted because that is how the `Primary` column renders.
fn parse_filter_bool(key: &str, value: &str) -> std::result::Result<bool, String> {
    match value.to_ascii_lowercase().as_str() {
        "true" | "yes" => Ok(true),
        "false" | "no" => Ok(false),
        _ => Err(format!(
            "invalid value '{value}' for filter '{key}': expected true or false"
        )),
    }
}

fn apply_filter(item: &PostgresServiceListItem, filters: &[PostgresListFilter]) -> bool {
    filters.iter().all(|filter| match filter {
        // Compared against the serde wire value (`Display`), not the Rust
        // Debug form: the latter never matches an `Unknown(..)` state.
        PostgresListFilter::State(want) => item
            .state
            .as_ref()
            .is_some_and(|state| state.to_string().eq_ignore_ascii_case(want)),
        PostgresListFilter::Region(want) => item.region.as_deref() == Some(want.as_str()),
        PostgresListFilter::Name(want) => item.name.as_deref() == Some(want.as_str()),
        PostgresListFilter::Provider(want) => item
            .provider
            .as_ref()
            .is_some_and(|provider| provider.to_string().eq_ignore_ascii_case(want)),
        PostgresListFilter::IsPrimary(want) => item.is_primary == Some(*want),
    })
}

fn state_label(s: Option<&clickhouse_cloud_api::models::PgStateProperty>) -> String {
    match s {
        Some(s) => serde_json::to_value(s)
            .ok()
            .and_then(|v| v.as_str().map(|s| s.to_string()))
            .unwrap_or_else(|| format!("{:?}", s)),
        None => ABSENT.to_string(),
    }
}

fn enum_label<T: serde::Serialize>(v: Option<&T>) -> String {
    match v {
        Some(v) => serde_json::to_value(v)
            .ok()
            .and_then(|v| v.as_str().map(|s| s.to_string()))
            .unwrap_or_default(),
        None => ABSENT.to_string(),
    }
}

pub(super) fn render_postgres_service(svc: &PostgresService) {
    println!("  ID: {}", or_absent(svc.id.as_ref()));
    println!("  Name: {}", or_absent(svc.name.as_deref()));
    println!("  State: {}", state_label(svc.state.as_ref()));
    println!("  Provider: {}", enum_label(svc.provider.as_ref()));
    println!("  Region: {}", or_absent(svc.region.as_deref()));
    println!("  Size: {}", enum_label(svc.size.as_ref()));
    println!("  Storage (GB): {}", or_absent(svc.storage_size));
    println!(
        "  PG version: {}",
        enum_label(svc.postgres_version.as_ref())
    );
    println!("  HA type: {}", enum_label(svc.ha_type.as_ref()));
    println!("  Standby count: {}", or_absent(svc.standby_count));
    println!("  Primary: {}", or_absent(svc.is_primary));
    println!(
        "  Deletion protection: {}",
        or_absent(svc.deletion_protection)
    );
    println!("  MCP enabled: {}", or_absent(svc.mcp_enabled));
    println!("  Host: {}", or_absent(svc.hostname.as_deref()));
    println!("  Username: {}", or_absent(svc.username.as_deref()));
    println!(
        "  Created: {}",
        or_absent(svc.created_at.map(crate::cloud::shared::format_rfc3339))
    );
    if let Some(svc_tags) = svc.tags.as_ref().filter(|t| !t.is_empty()) {
        let tags: Vec<String> = svc_tags
            .iter()
            .map(|t| match (t.key.as_deref(), t.value.as_deref()) {
                (key, Some(value)) => format!("{}={}", or_absent(key), value),
                (key, None) => or_absent(key).to_string(),
            })
            .collect();
        println!("  Tags: {}", tags.join(", "));
    }
    for line in postgres_restore_and_access_lines(svc) {
        println!("{}", line);
    }
}

fn postgres_restore_and_access_lines(svc: &PostgresService) -> Vec<String> {
    let mut lines = Vec::new();
    if let Some(at) = svc.earliest_restore_time {
        lines.push(format!(
            "  Earliest restore: {}",
            crate::cloud::shared::format_rfc3339(at)
        ));
    }
    let Some(rules) = svc.ip_access_list.as_ref() else {
        return lines;
    };
    if rules.is_empty() {
        lines.push("  IPv4 access rules: none".to_string());
        return lines;
    }
    lines.push("  IPv4 access rules:".to_string());
    for rule in rules {
        let mut line = format!(
            "    {}: {} ports {}",
            or_absent(rule.id.as_deref()),
            or_absent(rule.source.as_deref()),
            or_absent(rule.port_range.as_deref())
        );
        if let Some(description) = rule.description.as_deref().filter(|d| !d.is_empty()) {
            line.push_str(&format!(" ({description})"));
        }
        lines.push(line);
    }
    lines
}

/// Prints a password-free connection handoff. Port 5432 and database `postgres`
/// are hardcoded because the API does not expose them.
pub(super) fn render_postgres_connection_guidance(svc: &PostgresService) {
    let postgres_id = svc
        .id
        .as_ref()
        .map(ToString::to_string)
        .unwrap_or_else(|| "<postgres-id>".to_string());
    let host = svc
        .hostname
        .as_deref()
        .filter(|value| !value.is_empty())
        .unwrap_or("<host-from-get>");
    let username = svc
        .username
        .as_deref()
        .filter(|value| !value.is_empty())
        .unwrap_or("<username-from-get>");

    println!();
    println!("Connection: host={host} port=5432 database=postgres user={username}");
    println!(
        "Next: clickhousectl cloud postgres get --postgres {postgres_id} (wait for state=running and fill any placeholders)"
    );
    println!(
        "Verified TLS: clickhousectl cloud postgres certs get --postgres {postgres_id} --output ca.pem; see README for psql"
    );
}

fn merge_tags(
    existing: &[ResourceTagsV1],
    add: &[ResourceTagsV1],
    remove_keys: &[String],
) -> Vec<ResourceTagsV1> {
    let remove: std::collections::HashSet<&str> = remove_keys.iter().map(|s| s.as_str()).collect();
    let add_keys: std::collections::HashSet<&str> = add.iter().map(|t| t.key.as_str()).collect();

    let mut merged: Vec<ResourceTagsV1> = existing
        .iter()
        .filter(|t| !remove.contains(t.key.as_str()) && !add_keys.contains(t.key.as_str()))
        .cloned()
        .collect();
    merged.extend(add.iter().cloned());
    merged
}

/// Merges tag edits onto a GET response's tag list; fails if `tags` was omitted
/// or malformed, because PATCH replaces the entire tag set.
pub(super) fn merge_response_tags(
    current: Option<Vec<ResourceTagsV1Response>>,
    add: &[ResourceTagsV1],
    remove_keys: &[String],
) -> CloudResult<Vec<ResourceTagsV1>> {
    let current = current.ok_or_else(|| {
        CloudError::new(
            "the API response omitted the tags field or returned null, so the update cannot preserve \
             tags safely: an update replaces the tag set wholesale, and assuming an empty set \
             would delete any tags the service already has",
        )
    })?;
    let existing = current
        .into_iter()
        .map(ResourceTagsV1::try_from)
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| CloudError::new(error.to_string()))?;
    Ok(merge_tags(&existing, add, remove_keys))
}

pub struct PostgresCreateOptions<'a> {
    pub name: &'a str,
    pub region: &'a str,
    pub size: &'a str,
    pub provider: &'a str,
    pub pg_version: Option<&'a str>,
    pub ha_type: Option<&'a str>,
    pub standby_count: Option<i64>,
    pub tags: &'a [String],
    pub pg_config_file: Option<&'a Path>,
    pub pg_bouncer_config_file: Option<&'a Path>,
    pub ip_allow: &'a [PostgresIpAccessListEntry],
    pub block_public_access: bool,
}

pub struct PostgresUpdateOptions<'a> {
    pub name: Option<&'a str>,
    pub size: Option<&'a str>,
    pub ha_type: Option<&'a str>,
    pub standby_count: Option<i64>,
    pub deletion_protection: Option<bool>,
    pub mcp_enabled: Option<bool>,
    pub add_tag: &'a [String],
    pub remove_tag: &'a [String],
    pub clear_tags: bool,
    pub add_ip_allow: &'a [PostgresIpAccessListEntry],
    pub remove_ip_allow: &'a [String],
}

pub async fn postgres_list(
    client: &CloudClient,
    filters: &[PostgresListFilter],
    json: bool,
) -> CloudResult<()> {
    let org_id = resolve_org_id(client).await?;
    let items = client.list_postgres_services(&org_id).await?;
    let filtered: Vec<PostgresServiceListItem> = items
        .into_iter()
        .filter(|i| apply_filter(i, filters))
        .collect();

    if json {
        println!("{}", serde_json::to_string_pretty(&filtered)?);
        return Ok(());
    }

    if filtered.is_empty() {
        println!("No Postgres services found");
        return Ok(());
    }

    #[derive(Tabled)]
    struct Row {
        #[tabled(rename = "Name")]
        name: String,
        #[tabled(rename = "ID")]
        id: String,
        #[tabled(rename = "State")]
        state: String,
        #[tabled(rename = "Provider")]
        provider: String,
        #[tabled(rename = "Region")]
        region: String,
        #[tabled(rename = "Size")]
        size: String,
        #[tabled(rename = "PG")]
        pg: String,
        #[tabled(rename = "HA")]
        ha: String,
        #[tabled(rename = "Standbys")]
        standbys: String,
        #[tabled(rename = "Primary")]
        primary: String,
        #[tabled(rename = "Deletion protection")]
        deletion_protection: String,
    }

    let rows: Vec<Row> = filtered
        .into_iter()
        .map(|i| Row {
            name: or_absent(i.name.as_deref()),
            id: or_absent(i.id.as_ref()),
            state: state_label(i.state.as_ref()),
            provider: enum_label(i.provider.as_ref()),
            region: or_absent(i.region.as_deref()),
            size: enum_label(i.size.as_ref()),
            pg: enum_label(i.postgres_version.as_ref()),
            ha: enum_label(i.ha_type.as_ref()),
            standbys: or_absent(i.standby_count),
            primary: yes_no(i.is_primary),
            deletion_protection: yes_no(i.deletion_protection),
        })
        .collect();

    println!("{}", Table::new(rows).with(Style::markdown()));
    Ok(())
}

fn postgres_poll(org_id: &str, postgres_id: &str, field: &'static str) -> NextStep {
    NextStep::poll(
        &["postgres", "get", "--postgres", postgres_id],
        org_id,
        field,
    )
}

pub(super) fn postgres_provisioning_next(org_id: &str, svc: &PostgresService) -> Option<NextStep> {
    let id = svc.id.as_ref()?.to_string();
    Some(
        postgres_poll(org_id, &id, "state")
            .until(&[PgStateProperty::Running])
            // `stopped` (paused for non-payment) never becomes `running`;
            // `unavailable` may be transient, so it stays pending.
            .fail_on(&[PgStateProperty::Deleting, PgStateProperty::Stopped]),
    )
}

pub(super) fn postgres_promote_next(org_id: &str, postgres_id: &str) -> NextStep {
    postgres_poll(org_id, postgres_id, "isPrimary").until(&[true])
}

/// A deleted service is gone from `postgres get`; `deleting` is pending here,
/// although it fails a provisioning wait.
fn postgres_delete_next(org_id: &str, postgres_id: &str) -> NextStep {
    postgres_poll(org_id, postgres_id, "state").until_error_code(CloudErrorCode::ResourceNotFound)
}

/// The Postgres service a `--wait` on `operation` follows; `change` names it,
/// e.g. "the creation".
pub(super) fn postgres_subject(
    postgres_id: &str,
    operation: &'static str,
    change: &str,
) -> Subject {
    Subject::new(
        "postgres",
        postgres_id,
        operation,
        format!("{change} of Postgres service {postgres_id}"),
    )
}

/// Settles `create`, `restore` and `read-replica create` on the provisioning of
/// the NEW service `svc` and prints it. The final polled service keeps the
/// accepted response's one-time `password` and `connectionString`. Human mode
/// prints the accepted service before calling this. `operation` and `change`
/// name the command for progress, as in [`postgres_subject`].
pub(super) async fn settle_new_postgres_service(
    client: &CloudClient,
    org_id: &str,
    waiter: &Waiter,
    svc: PostgresService,
    (operation, change): (&'static str, &str),
    json: bool,
) -> CloudResult<()> {
    let (Some(id), Some(next)) = (
        svc.id.as_ref().map(ToString::to_string),
        postgres_provisioning_next(org_id, &svc),
    ) else {
        if json {
            println!("{}", json_with_next(&svc, None)?);
        }
        if waiter.requested() {
            return Err(CloudError::new(
                "the service was created, but the API response omitted its ID, so --wait cannot \
                 follow it; find it with `clickhousectl cloud postgres list`",
            ));
        }
        return Ok(());
    };
    let subject = postgres_subject(&id, operation, change);
    let completion = Completion::new(subject, next, || client.get_postgres_service(org_id, &id));
    waiter
        .settle_with(svc, completion, keep_one_time_credentials)
        .await
        .print(|svc, next| {
            if json {
                println!("{}", json_with_next(&svc, next)?);
            } else if next.is_none() {
                println!();
                println!(
                    "{}",
                    postgres_now(&svc, "state", &state_label(svc.state.as_ref()))
                );
            }
            Ok(())
        })
}

/// Replaces the accepted service with the final polled one, keeping the
/// credentials only the accepted response carries.
fn keep_one_time_credentials(accepted: &mut PostgresService, polled: PostgresService) {
    let password = accepted.password.take();
    let connection_string = accepted.connection_string.take();
    *accepted = PostgresService {
        password: password.or(polled.password),
        connection_string: connection_string.or(polled.connection_string),
        ..polled
    };
}

/// "Postgres service <NAME> is now <FIELD> <VALUE>", after a wait that completed.
pub(super) fn postgres_now(svc: &PostgresService, field: &str, value: &str) -> String {
    format!(
        "Postgres service {} is now {field} {value}",
        or_absent(svc.name.as_deref())
    )
}

/// Emits a `size` poll hint only for resizes without HA/standby changes:
/// `haType` and `standbyCount` flip immediately on acceptance before standbys
/// exist, so no `postgres get` field confirms completion.
fn postgres_update_next(
    org_id: &str,
    postgres_id: &str,
    size: Option<&PgSize>,
    changes_standbys: bool,
) -> Option<NextStep> {
    match (size, changes_standbys) {
        (Some(size), false) => Some(
            postgres_poll(org_id, postgres_id, "size")
                .until(std::slice::from_ref(size))
                .every(30),
        ),
        _ => None,
    }
}

pub async fn postgres_get(client: &CloudClient, postgres_id: &str, json: bool) -> CloudResult<()> {
    let org_id = resolve_org_id(client).await?;
    let svc = client.get_postgres_service(&org_id, postgres_id).await?;

    if json {
        println!("{}", serde_json::to_string_pretty(&svc)?);
    } else {
        // `get` does not return credentials (only `create` and `reset-password` do).
        render_postgres_service(&svc);
        render_postgres_connection_guidance(&svc);
    }
    Ok(())
}

/// Formats one-time post-create credentials, or a warning if `password` was omitted.
/// Never substitutes a placeholder (which looks like a real password), and skips
/// reset advice when `connection_string` is present because it embeds the password.
fn postgres_credentials_block(
    username: Option<&str>,
    password: Option<&str>,
    connection_string: Option<&str>,
    postgres_id: Option<&PgIdProperty>,
) -> String {
    match (password, connection_string, postgres_id) {
        (Some(password), _, _) => format!(
            "Credentials (save these — password shown only once):\n  Username: {}\n  Password: {}",
            or_absent(username),
            password
        ),
        (None, Some(_), _) => "WARNING: the API response omitted the `password` field, so the \
                               password cannot be shown on its own.\nThe connection string below \
                               embeds it, so no password reset is needed."
            .to_string(),
        (None, None, Some(id)) => format!(
            "WARNING: the API response omitted the one-time password, so it cannot be shown.\n\
             The service was created; reset the password to get a usable credential:\n  \
             clickhousectl cloud postgres reset-password --postgres {} --generate",
            id
        ),
        (None, None, None) => "WARNING: the API response omitted the one-time password, so it \
                               cannot be shown.\nThe service was created; once you have its id, \
                               reset the password with `clickhousectl cloud postgres \
                               reset-password --postgres <ID_OR_NAME> --generate` to get a usable credential."
            .to_string(),
    }
}

fn parse_standby_count(
    standby_count: Option<i64>,
    ha_type: Option<&PgHaType>,
) -> CloudResult<Option<PgStandbyCount>> {
    let Some(count) = standby_count else {
        return Ok(None);
    };
    let accepted: &[i64] = match ha_type {
        Some(PgHaType::None) => &[0],
        Some(PgHaType::Async) => &[1],
        Some(PgHaType::Sync) => &[1, 2],
        Some(PgHaType::Unknown(_)) | None => &[],
    };
    if let Some(ha_type) = ha_type.filter(|_| !accepted.is_empty())
        && !accepted.contains(&count)
    {
        let accepted: Vec<String> = accepted.iter().map(i64::to_string).collect();
        return Err(CloudError::usage(format!(
            "--standby-count {count} is not valid with --ha-type {ha_type}, which takes {}",
            accepted.join(" or ")
        )));
    }
    Ok(Some(PgStandbyCount::from(count)))
}

fn build_postgres_create_request(
    opts: &PostgresCreateOptions<'_>,
) -> CloudResult<PostgresServicePostRequest> {
    let provider: PgProvider = parse_serde_enum(opts.provider, "provider", PgProvider::VALUES)?;
    let size = parse_pg_size(opts.size)?;
    let pg_version: Option<PgVersion> = opts
        .pg_version
        .map(|v| parse_serde_enum(v, "pg-version", PgVersion::VALUES))
        .transpose()?;
    let ha_type: Option<PgHaType> = opts
        .ha_type
        .map(|v| parse_serde_enum(v, "ha-type", PgHaType::VALUES))
        .transpose()?;
    let standby_count = parse_standby_count(opts.standby_count, ha_type.as_ref())?;
    let tags = parse_tags(opts.tags)?;
    let pg_config = opts.pg_config_file.map(load_pg_config_file).transpose()?;
    let pg_bouncer_config = opts
        .pg_bouncer_config_file
        .map(|path| load_json_file::<PgBouncerConfig>("--pg-bouncer-config-file", path))
        .transpose()?;

    Ok(PostgresServicePostRequest {
        name: opts.name.to_string(),
        provider,
        region: opts.region.to_string(),
        size,
        postgres_version: pg_version,
        ha_type,
        tags,
        pg_config,
        pg_bouncer_config,
        ip_access_list: postgres_create_ip_access_list(opts.ip_allow, opts.block_public_access),
        standby_count,
    })
}

pub async fn postgres_create(
    client: &CloudClient,
    opts: PostgresCreateOptions<'_>,
    wait: WaitArgs,
    json: bool,
) -> CloudResult<()> {
    let waiter = wait.waiter(json);
    let req = build_postgres_create_request(&opts)?;

    let org_id = resolve_org_id(client).await?;
    let svc = client.create_postgres_service(&org_id, &req).await?;

    // Human mode shows the one-time password before any wait begins; JSON
    // keeps it in the one object printed when the wait ends.
    if !json {
        println!("Postgres service created");
        println!();
        render_postgres_service(&svc);
        println!();
        let connection_string = svc
            .connection_string
            .as_deref()
            .filter(|conn| !conn.is_empty());
        println!(
            "{}",
            postgres_credentials_block(
                svc.username.as_deref(),
                svc.password.as_deref(),
                connection_string,
                svc.id.as_ref()
            )
        );
        if let Some(conn) = connection_string {
            println!("  Connection string: {}", conn);
        }
    }
    settle_new_postgres_service(
        client,
        &org_id,
        &waiter,
        svc,
        ("create", "the creation"),
        json,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
pub(super) fn build_postgres_update_request(
    name: Option<&str>,
    size: Option<PgSize>,
    ha_type: Option<PgHaType>,
    standby_count: Option<PgStandbyCount>,
    deletion_protection: Option<bool>,
    mcp_enabled: Option<bool>,
    tags: Option<Vec<ResourceTagsV1>>,
    ip_access_list: Option<PostgresIpAccessListPatch>,
) -> PostgresServicePatchRequest {
    PostgresServicePatchRequest {
        deletion_protection,
        name: name.map(str::to_string),
        size,
        ha_type,
        tags,
        ip_access_list,
        mcp_enabled,
        standby_count,
    }
}

pub async fn postgres_update(
    client: &CloudClient,
    postgres_id: &str,
    opts: PostgresUpdateOptions<'_>,
    wait: WaitArgs,
    json: bool,
) -> CloudResult<()> {
    let waiter = wait.waiter(json);
    let size = opts.size.map(parse_pg_size).transpose()?;
    let ha_type = opts
        .ha_type
        .map(|v| parse_serde_enum::<PgHaType>(v, "ha-type", PgHaType::VALUES))
        .transpose()?;
    let standby_count = parse_standby_count(opts.standby_count, ha_type.as_ref())?;

    let org_id = resolve_org_id(client).await?;

    // Clearing is already a complete replacement, so it never needs a GET.
    // The API clears tags when PATCH omits them, even for a rename or resize.
    // Every other update must preserve a complete current tag snapshot.
    let tags = if opts.clear_tags {
        Some(Vec::new())
    } else {
        let current = client.get_postgres_service(&org_id, postgres_id).await?;
        let add = parse_tags(opts.add_tag)?.unwrap_or_default();
        Some(merge_response_tags(current.tags, &add, opts.remove_tag)?)
    };

    let (resizes, changes_standbys) =
        (size.is_some(), ha_type.is_some() || standby_count.is_some());
    let next = postgres_update_next(&org_id, postgres_id, size.as_ref(), changes_standbys);
    let ip_access_list =
        build_postgres_ip_access_list_patch(opts.add_ip_allow, opts.remove_ip_allow);
    let req = build_postgres_update_request(
        opts.name,
        size,
        ha_type,
        standby_count,
        opts.deletion_protection,
        opts.mcp_enabled,
        tags,
        ip_access_list,
    );

    let svc = client
        .patch_postgres_service(&org_id, postgres_id, &req)
        .await?;

    let print_accepted = |svc: &PostgresService, next: Option<NextStep>| -> CloudResult<()> {
        if json {
            println!("{}", json_with_next(svc, next)?);
        } else if resizes || changes_standbys {
            println!("Postgres service update accepted");
            println!();
            render_postgres_service(svc);
            if resizes {
                eprint_background_change(
                    "The resize",
                    &cloud_command(&["postgres", "get", "--postgres", postgres_id], &org_id),
                );
            }
            if changes_standbys {
                eprintln!("{HA_CHANGE_NOTE}");
            }
        } else {
            println!("Postgres service updated");
            println!();
            render_postgres_service(svc);
        }
        Ok(())
    };
    // Only a resize without HA changes has a `next` (clap refuses --wait with
    // --ha-type and --standby-count); every other update applies at once, so
    // --wait has nothing to wait for.
    let Some(next) = next else {
        return print_accepted(&svc, None);
    };
    let completion = Completion::new(
        postgres_subject(postgres_id, "update", "the resize"),
        next,
        || client.get_postgres_service(&org_id, postgres_id),
    );
    waiter
        .settle(svc, completion)
        .await
        .print(|svc, next| match next {
            None if !json => {
                println!(
                    "{}",
                    postgres_now(&svc, "size", &enum_label(svc.size.as_ref()))
                );
                println!();
                render_postgres_service(&svc);
                Ok(())
            }
            next => print_accepted(&svc, next),
        })
}

const HA_CHANGE_NOTE: &str = "The HA type and standby count already show the new values, but \
     standbys are still being added or removed in the background, which can take several minutes. \
     Check `pg_stat_replication` on the primary through psql: an added standby is ready once it is \
     listed.";

pub async fn postgres_delete(
    client: &CloudClient,
    postgres_id: &str,
    wait: WaitArgs,
    json: bool,
) -> CloudResult<()> {
    let org_id = resolve_org_id(client).await?;
    let waiter = wait.waiter(json);

    // The delete endpoint returns no resource; fetch beforehand so `--json`
    // emits the service object consistently with other `cloud postgres` commands.
    let svc = client.get_postgres_service(&org_id, postgres_id).await?;

    client.delete_postgres_service(&org_id, postgres_id).await?;

    let completion = Completion::new(
        postgres_subject(postgres_id, "delete", "the deletion"),
        postgres_delete_next(&org_id, postgres_id),
        || client.get_postgres_service(&org_id, postgres_id),
    );
    // Stdout stays the service read before the delete: a deleted service has
    // no final state.
    waiter
        .settle_with(svc, completion, |_, _: PostgresService| ())
        .await
        .print(|svc, next| {
            if json {
                println!("{}", json_with_next(&svc, next)?);
            } else if next.is_none() {
                println!("Postgres service {} deleted", postgres_id);
            } else {
                println!("Postgres service {} deletion initiated", postgres_id);
            }
            Ok(())
        })
}

pub async fn postgres_certs_get(
    client: &CloudClient,
    postgres_id: &str,
    output: Option<&Path>,
    json: bool,
) -> CloudResult<()> {
    let org_id = resolve_org_id(client).await?;
    let pem = client
        .get_postgres_service_certs(&org_id, postgres_id)
        .await?;

    if let Some(path) = output {
        write_pem_file(path, &pem)?;
        if json {
            println!(
                "{}",
                serde_json::to_string_pretty(&serde_json::json!({
                    "path": path.display().to_string(),
                }))?
            );
        } else {
            println!("Wrote CA certificate to {}", path.display());
        }
        return Ok(());
    }

    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({ "certificate": pem }))?
        );
    } else {
        print!("{}", pem);
        if !pem.ends_with('\n') {
            println!();
        }
    }
    Ok(())
}

pub async fn postgres_reset_password(
    client: &CloudClient,
    postgres_id: &str,
    password: Option<&str>,
    generate: bool,
    json: bool,
) -> CloudResult<()> {
    let org_id = resolve_org_id(client).await?;

    let pw = match (password, generate) {
        (Some(p), false) => {
            validate_password(p)?;
            p.to_string()
        }
        (None, true) => generate_compliant_password(),
        (None, false) => {
            unreachable!("clap ArgGroup(\"password_source\") requires --password or --generate")
        }
        (Some(_), true) => unreachable!("clap conflicts_with prevents this"),
    };

    let req = PostgresServiceSetPassword {
        password: pw.clone(),
    };
    let out = client
        .set_postgres_service_password(&org_id, postgres_id, &req)
        .await?;
    let password = out.password.unwrap_or(pw);

    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "password": password,
            }))?
        );
    } else {
        println!("Password reset successfully");
        if generate {
            println!();
            println!("Generated password (save this — not recoverable):");
            println!("  {}", password);
        }
        println!();
        println!("Connection details: clickhousectl cloud postgres get --postgres {postgres_id}");
    }
    Ok(())
}

pub async fn postgres_state_change(
    client: &CloudClient,
    postgres_id: &str,
    cmd: PostgresServiceSetStateCommand,
    json: bool,
) -> CloudResult<()> {
    let org_id = resolve_org_id(client).await?;
    let svc = client
        .set_postgres_service_state(&org_id, postgres_id, cmd)
        .await?;

    if json {
        println!("{}", serde_json::to_string_pretty(&svc)?);
    } else {
        println!("State change accepted");
        println!();
        render_postgres_service(&svc);
    }
    Ok(())
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    #[test]
    fn postgres_update_next_polls_size_only() {
        let size = parse_pg_size("c6gd.large").unwrap();
        let svc = serde_json::to_value(PostgresService {
            size: Some(size.clone()),
            ..PostgresService::default()
        })
        .unwrap();
        let next = postgres_update_next("org-1", "pg-1", Some(&size), false).unwrap();
        assert_eq!(
            next.command,
            "clickhousectl cloud postgres get --postgres pg-1 --org org-1 --json"
        );
        assert_eq!(next.field, "size");
        assert_eq!(next.until, [svc[next.field].clone()]);
        for (size, changes_standbys) in [(None, true), (Some(&size), true), (None, false)] {
            assert_eq!(
                postgres_update_next("org-1", "pg-1", size, changes_standbys),
                None
            );
        }
    }

    #[test]
    fn parse_standby_count_accepts_each_count_its_ha_type_takes() {
        assert_eq!(
            parse_standby_count(None, Some(&PgHaType::Sync)).unwrap(),
            None
        );
        for (ha_type, count, expected) in [
            (PgHaType::None, 0, PgStandbyCount::Zero),
            (PgHaType::Async, 1, PgStandbyCount::One),
            (PgHaType::Sync, 1, PgStandbyCount::One),
            (PgHaType::Sync, 2, PgStandbyCount::Two),
        ] {
            assert_eq!(
                parse_standby_count(Some(count), Some(&ha_type)).unwrap(),
                Some(expected)
            );
        }
    }

    #[test]
    fn parse_standby_count_rejects_a_count_its_ha_type_does_not_take() {
        for (ha_type, count) in [
            (PgHaType::None, 1),
            (PgHaType::None, 2),
            (PgHaType::Async, 0),
            (PgHaType::Async, 2),
            (PgHaType::Sync, 0),
        ] {
            let error = parse_standby_count(Some(count), Some(&ha_type)).unwrap_err();
            assert_eq!(error.kind, crate::cloud::client::CloudErrorKind::Usage);
            assert!(
                error.message.contains("--standby-count"),
                "{}",
                error.message
            );
            assert!(error.message.contains("--ha-type"), "{}", error.message);
            assert!(
                error.message.contains(&ha_type.to_string()),
                "{}",
                error.message
            );
        }
    }

    #[test]
    fn parse_standby_count_leaves_other_ha_types_to_the_server() {
        for ha_type in [None, Some(PgHaType::Unknown("quorum".into()))] {
            for count in 0..=2 {
                assert_eq!(
                    parse_standby_count(Some(count), ha_type.as_ref()).unwrap(),
                    Some(PgStandbyCount::from(count))
                );
            }
        }
    }

    #[test]
    fn postgres_provisioning_next_needs_the_new_service_id() {
        assert_eq!(
            postgres_provisioning_next("org-1", &PostgresService::default()),
            None
        );
    }

    fn service_field(svc: PostgresService, field: &str) -> serde_json::Value {
        serde_json::to_value(svc).unwrap()[field].clone()
    }

    #[test]
    fn postgres_provisioning_next_follows_the_new_service_until_running() {
        let svc = PostgresService {
            id: Some(pg_test_id()),
            ..PostgresService::default()
        };
        let next = postgres_provisioning_next("org-1", &svc).unwrap();
        assert_eq!(
            next.command,
            format!(
                "clickhousectl cloud postgres get --postgres {} --org org-1 --json",
                pg_test_id()
            )
        );
        let state = |state| {
            service_field(
                PostgresService {
                    state: Some(state),
                    ..PostgresService::default()
                },
                next.field,
            )
        };
        assert_eq!(next.until, [state(PgStateProperty::Running)]);
        assert_eq!(
            next.fail_on,
            [
                state(PgStateProperty::Deleting),
                state(PgStateProperty::Stopped)
            ]
        );
    }

    #[test]
    fn postgres_promote_next_polls_is_primary_until_true() {
        let next = postgres_promote_next("org-1", "pg-1");
        let primary = service_field(
            PostgresService {
                is_primary: Some(true),
                ..PostgresService::default()
            },
            next.field,
        );
        assert_eq!(next.until, [primary]);
        assert!(next.fail_on.is_empty());
    }

    #[test]
    fn postgres_delete_next_is_done_only_when_the_service_is_gone() {
        let next = postgres_delete_next("org-1", "pg-1");
        assert_eq!(
            next.command,
            "clickhousectl cloud postgres get --postgres pg-1 --org org-1 --json"
        );
        // `deleting` is pending, not a failure, while a delete runs.
        assert!(next.until.is_empty() && next.fail_on.is_empty());
        assert_eq!(
            next.until_error_code,
            Some(CloudErrorCode::ResourceNotFound)
        );
        let deleting = service_field(
            PostgresService {
                state: Some(PgStateProperty::Deleting),
                ..PostgresService::default()
            },
            next.field,
        );
        assert_eq!(deleting, "deleting");
    }

    #[test]
    fn a_waited_service_keeps_the_one_time_credentials_of_the_accepted_one() {
        let mut accepted = PostgresService {
            id: Some(pg_test_id()),
            state: Some(PgStateProperty::Creating),
            password: Some("one-time".into()),
            connection_string: Some("postgres://u:one-time@h".into()),
            ..PostgresService::default()
        };
        let polled = PostgresService {
            id: Some(pg_test_id()),
            state: Some(PgStateProperty::Running),
            hostname: Some("h".into()),
            ..PostgresService::default()
        };
        keep_one_time_credentials(&mut accepted, polled);
        assert_eq!(accepted.state, Some(PgStateProperty::Running));
        assert_eq!(accepted.hostname.as_deref(), Some("h"));
        assert_eq!(accepted.password.as_deref(), Some("one-time"));
        assert_eq!(
            accepted.connection_string.as_deref(),
            Some("postgres://u:one-time@h")
        );
    }

    #[test]
    fn parses_postgres_list_filter_keys_case_insensitively() {
        assert_eq!(
            parse_postgres_list_filter("ISPRIMARY=YES"),
            Ok(PostgresListFilter::IsPrimary(true))
        );
        assert_eq!(
            parse_postgres_list_filter(" state = running "),
            Ok(PostgresListFilter::State("running".to_string()))
        );
        assert_eq!(
            parse_postgres_list_filter("isPrimary=no"),
            Ok(PostgresListFilter::IsPrimary(false))
        );
        assert_eq!(
            parse_postgres_list_filter("isPrimary=false"),
            Ok(PostgresListFilter::IsPrimary(false))
        );
    }

    #[test]
    fn rejects_malformed_postgres_list_filters() {
        for (raw, expected) in [
            ("bogus=1", &["'bogus'"][..]),
            ("state=", &["'state'", "state=VALUE"][..]),
            ("name=   ", &["'name'", "name=VALUE"][..]),
            (
                "isPrimary=maybe",
                &["'maybe'", "'isPrimary'", "true", "false"][..],
            ),
            ("state", &["'state'", "KEY=VALUE"][..]),
        ] {
            let error = parse_postgres_list_filter(raw).unwrap_err();
            for identifier in expected {
                assert!(error.contains(identifier), "{raw}: {error}");
            }
        }
        for raw in ["bogus=1", "state"] {
            let error = parse_postgres_list_filter(raw).unwrap_err();
            assert!(
                error.contains("state, region, name, provider, isPrimary"),
                "{raw}: {error}"
            );
        }
    }

    #[test]
    fn validate_password_rules() {
        for weak in [
            "Short1",
            "alllowercase12345",
            "ALLUPPERCASE12345",
            "NoDigitsHereAtAll",
        ] {
            let error = validate_password(weak).unwrap_err();
            assert_eq!(
                error.kind,
                crate::cloud::client::CloudErrorKind::Usage,
                "{weak}"
            );
        }
        assert!(validate_password("Valid1Password").is_ok());
    }

    #[test]
    fn generated_password_is_compliant() {
        let pw = generate_compliant_password();
        assert!(validate_password(&pw).is_ok());
    }

    #[test]
    fn merge_tags_adds_and_removes() {
        let existing = vec![
            ResourceTagsV1 {
                key: "env".into(),
                value: Some("dev".into()),
            },
            ResourceTagsV1 {
                key: "team".into(),
                value: Some("data".into()),
            },
        ];
        let add = vec![ResourceTagsV1 {
            key: "env".into(),
            value: Some("prod".into()),
        }];
        let remove = vec!["team".to_string()];
        let out = merge_tags(&existing, &add, &remove);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].key, "env");
        assert_eq!(out[0].value.as_deref(), Some("prod"));
    }

    #[test]
    fn merge_response_tags_refuses_absent_tags() {
        let add = vec![ResourceTagsV1 {
            key: "env".into(),
            value: Some("prod".into()),
        }];
        let err = merge_response_tags(None, &add, &[])
            .unwrap_err()
            .to_string();
        assert!(err.contains("tags"), "unexpected error: {err}");
    }

    #[test]
    fn merge_response_tags_merges_an_empty_tag_list() {
        let add = vec![ResourceTagsV1 {
            key: "env".into(),
            value: Some("prod".into()),
        }];
        let out = merge_response_tags(Some(vec![]), &add, &[]).unwrap();
        assert_eq!(out, add);
    }

    #[test]
    fn build_postgres_update_request_omits_name_when_not_given() {
        let req = build_postgres_update_request(None, None, None, None, None, None, None, None);
        assert!(req.name.is_none());
        assert!(req.size.is_none());
        assert!(req.ha_type.is_none());
        assert!(req.deletion_protection.is_none());
        assert!(req.tags.is_none());
        assert!(req.ip_access_list.is_none());
        assert!(req.mcp_enabled.is_none());
        assert!(req.standby_count.is_none());
        assert_eq!(serde_json::to_value(req).unwrap(), serde_json::json!({}));
    }

    #[test]
    fn build_postgres_update_request_clears_tags_explicitly() {
        let req = build_postgres_update_request(
            None,
            None,
            None,
            None,
            None,
            None,
            Some(Vec::new()),
            None,
        );

        assert_eq!(req.tags, Some(Vec::new()));
        assert_eq!(
            serde_json::to_value(req).unwrap(),
            serde_json::json!({"tags": []})
        );
    }

    #[test]
    fn build_postgres_update_request_sets_name_when_given() {
        let req = build_postgres_update_request(
            Some("renamed-pg"),
            Some(PgSize::C6gd_large),
            Some(PgHaType::Sync),
            Some(PgStandbyCount::One),
            Some(true),
            Some(true),
            Some(vec![ResourceTagsV1 {
                key: "env".into(),
                value: Some("prod".into()),
            }]),
            build_postgres_ip_access_list_patch(
                &[access_rule("203.0.113.0/24", "5432", Some("office"))],
                &["rule-1".to_string()],
            ),
        );
        assert_eq!(req.name.as_deref(), Some("renamed-pg"));
        assert!(req.size.is_some());
        assert_eq!(req.ha_type, Some(PgHaType::Sync));
        assert_eq!(req.standby_count, Some(PgStandbyCount::One));
        assert_eq!(serde_json::to_value(&req).unwrap()["standbyCount"], 1);
        assert_eq!(req.deletion_protection, Some(true));
        assert_eq!(serde_json::to_value(&req).unwrap()["mcpEnabled"], true);
        assert_eq!(req.tags.as_ref().unwrap().len(), 1);
        assert_eq!(
            serde_json::to_value(&req).unwrap()["ipAccessList"],
            serde_json::json!({
                "add": [{"source": "203.0.113.0/24", "portRange": "5432", "description": "office"}],
                "remove": [{"id": "rule-1"}]
            })
        );
    }

    #[test]
    fn build_postgres_update_request_sends_boolean_toggles_off() {
        let req = build_postgres_update_request(
            None,
            None,
            None,
            None,
            Some(false),
            Some(false),
            None,
            None,
        );

        assert_eq!(
            serde_json::to_value(req).unwrap(),
            serde_json::json!({"deletionProtection": false, "mcpEnabled": false})
        );
    }

    pub(in crate::cloud::postgres) fn access_rule(
        source: &str,
        port_range: &str,
        description: Option<&str>,
    ) -> PostgresIpAccessListEntry {
        PostgresIpAccessListEntry {
            description: description.map(str::to_string),
            id: None,
            port_range: port_range.to_string(),
            source: source.to_string(),
        }
    }

    #[test]
    fn parses_postgres_ip_access_rules() {
        for (value, source, ports, description) in [
            ("203.0.113.7:5432", "203.0.113.7", "5432", None),
            (
                "10.0.0.0/8:6432=office",
                "10.0.0.0/8",
                "6432",
                Some("office"),
            ),
            ("0.0.0.0/0:5432..6432", "0.0.0.0/0", "5432..6432", None),
            ("192.0.2.1:1..65535=", "192.0.2.1", "1..65535", Some("")),
            ("192.0.2.1:05432", "192.0.2.1", "5432", None),
            ("192.0.2.1:5432..5432", "192.0.2.1", "5432..5432", None),
            (
                "192.0.2.0/24:5432=a=b: c \u{1f418}",
                "192.0.2.0/24",
                "5432",
                Some("a=b: c \u{1f418}"),
            ),
        ] {
            assert_eq!(
                parse_postgres_ip_access_entry(value).unwrap(),
                access_rule(source, ports, description),
                "{value}"
            );
        }
    }

    #[test]
    fn rejects_malformed_postgres_ip_access_rules() {
        for value in [
            "",
            ":5432",
            "203.0.113.7",
            "203.0.113.7=office",
            "203.0.113.7:",
            "203.0.113.7:0",
            "203.0.113.7:65536",
            "203.0.113.7:+5432",
            "203.0.113.7:-1",
            "203.0.113.7:5432-6432",
            "203.0.113.7:6432..5432",
            "203.0.113.7:5432..",
            "203.0.113.7:..6432",
            "203.0.113.7:5432..6432..7432",
            "203.0.113.7:postgres",
            "203.0.113.7: 5432",
            "10.0.0.0/33:5432",
            "10.0.0.0/8/9:5432",
            "not-an-ip:5432",
            "2001:db8::1:5432",
            "[2001:db8::1]:5432",
            "=office:5432",
        ] {
            let error = parse_postgres_ip_access_entry(value).unwrap_err();
            assert!(error.contains("IP_OR_CIDR:PORTS"), "{value}: {error}");
        }
    }

    #[test]
    fn postgres_create_ip_access_list_distinguishes_omitted_from_empty() {
        assert_eq!(postgres_create_ip_access_list(&[], false), None);
        assert_eq!(postgres_create_ip_access_list(&[], true), Some(Vec::new()));
        let rules = vec![
            access_rule("203.0.113.0/24", "5432", None),
            access_rule("203.0.113.0/24", "6432", Some("pooler")),
        ];
        assert_eq!(
            postgres_create_ip_access_list(&rules, false),
            Some(rules.clone())
        );
    }

    fn create_options<'a>(
        ip_allow: &'a [PostgresIpAccessListEntry],
        block_public_access: bool,
    ) -> PostgresCreateOptions<'a> {
        PostgresCreateOptions {
            name: "pg1",
            region: "us-east-1",
            size: "c6gd.large",
            provider: "aws",
            pg_version: None,
            ha_type: None,
            standby_count: None,
            tags: &[],
            pg_config_file: None,
            pg_bouncer_config_file: None,
            ip_allow,
            block_public_access,
        }
    }

    #[test]
    fn build_postgres_create_request_minimal_omits_access_rules() {
        let req = build_postgres_create_request(&create_options(&[], false)).unwrap();
        assert_eq!(req.name, "pg1");
        assert_eq!(req.provider, PgProvider::Aws);
        assert_eq!(req.region, "us-east-1");
        assert_eq!(req.size, PgSize::C6gd_large);
        assert!(req.postgres_version.is_none());
        assert!(req.ha_type.is_none());
        assert!(req.tags.is_none());
        assert!(req.pg_config.is_none());
        assert!(req.pg_bouncer_config.is_none());
        assert!(req.ip_access_list.is_none());
        assert!(req.standby_count.is_none());
        assert!(
            serde_json::to_value(&req)
                .unwrap()
                .get("ipAccessList")
                .is_none()
        );
    }

    #[test]
    fn build_postgres_create_request_rejects_a_standby_count_the_ha_type_refuses() {
        let options = PostgresCreateOptions {
            ha_type: Some("none"),
            standby_count: Some(2),
            ..create_options(&[], false)
        };
        let error = build_postgres_create_request(&options).unwrap_err();
        assert_eq!(error.kind, crate::cloud::client::CloudErrorKind::Usage);
    }

    #[test]
    fn build_postgres_create_request_sends_rules_or_an_empty_list() {
        let blocked = build_postgres_create_request(&create_options(&[], true)).unwrap();
        assert_eq!(
            serde_json::to_value(&blocked).unwrap()["ipAccessList"],
            serde_json::json!([])
        );

        let rules = vec![
            access_rule("203.0.113.0/24", "5432", Some("office")),
            access_rule("198.51.100.7", "5432..6432", None),
        ];
        let options = PostgresCreateOptions {
            pg_version: Some("17"),
            ha_type: Some("sync"),
            standby_count: Some(1),
            tags: &["env=prod".to_string()][..],
            ..create_options(&rules, false)
        };
        let req = build_postgres_create_request(&options).unwrap();
        assert_eq!(req.postgres_version, Some(PgVersion::_17));
        assert_eq!(req.ha_type, Some(PgHaType::Sync));
        assert_eq!(req.standby_count, Some(PgStandbyCount::One));
        assert_eq!(serde_json::to_value(&req).unwrap()["standbyCount"], 1);
        assert_eq!(req.tags.as_ref().unwrap().len(), 1);
        assert_eq!(req.ip_access_list.as_ref(), Some(&rules));
        assert_eq!(
            serde_json::to_value(&req).unwrap()["ipAccessList"],
            serde_json::json!([
                {"source": "203.0.113.0/24", "portRange": "5432", "description": "office"},
                {"source": "198.51.100.7", "portRange": "5432..6432"}
            ])
        );
    }

    #[test]
    fn build_postgres_ip_access_list_patch_minimal_and_maximal() {
        assert_eq!(build_postgres_ip_access_list_patch(&[], &[]), None);

        let only_remove =
            build_postgres_ip_access_list_patch(&[], &["rule-1".to_string()]).unwrap();
        assert_eq!(
            serde_json::to_value(only_remove).unwrap(),
            serde_json::json!({"add": [], "remove": [{"id": "rule-1"}]})
        );

        let rules = vec![
            access_rule("203.0.113.0/24", "5432", Some("office")),
            access_rule("198.51.100.7", "6432", None),
        ];
        let patch = build_postgres_ip_access_list_patch(
            &rules,
            &["rule-1".to_string(), "rule-2".to_string()],
        )
        .unwrap();
        assert_eq!(patch.add, rules);
        assert!(patch.add.iter().all(|rule| rule.id.is_none()));
        assert_eq!(
            patch.remove,
            vec![
                PostgresIpAccessListRuleReference {
                    id: "rule-1".into()
                },
                PostgresIpAccessListRuleReference {
                    id: "rule-2".into()
                },
            ]
        );
    }

    #[test]
    fn postgres_service_view_shows_restore_point_and_access_rules_when_present() {
        assert!(postgres_restore_and_access_lines(&PostgresService::default()).is_empty());

        let blocked = PostgresService {
            ip_access_list: Some(Vec::new()),
            ..Default::default()
        };
        assert_eq!(
            postgres_restore_and_access_lines(&blocked),
            vec!["  IPv4 access rules: none"]
        );

        let svc = PostgresService {
            earliest_restore_time: Some("2026-10-01T12:00:00Z".parse().unwrap()),
            ip_access_list: Some(vec![
                clickhouse_cloud_api::models::PostgresIpAccessListEntryResponse {
                    description: Some("office".into()),
                    id: Some("rule-1".into()),
                    port_range: Some("5432..6432".into()),
                    source: Some("203.0.113.0/24".into()),
                },
                Default::default(),
            ]),
            ..Default::default()
        };
        let lines = postgres_restore_and_access_lines(&svc);
        assert_eq!(lines.len(), 4, "{lines:?}");
        assert!(lines[0].contains("2026-10-01T12:00:00"), "{lines:?}");
        for value in ["rule-1", "203.0.113.0/24", "5432..6432", "office"] {
            assert!(lines[2].contains(value), "{value}: {lines:?}");
        }
        assert_eq!(lines[3].matches(ABSENT).count(), 3, "{lines:?}");
    }

    #[test]
    fn merge_response_tags_merges_returned_tags() {
        let current = vec![
            ResourceTagsV1Response {
                key: Some("env".into()),
                value: Some("dev".into()),
            },
            ResourceTagsV1Response {
                key: Some("team".into()),
                value: Some("data".into()),
            },
        ];
        let add = vec![ResourceTagsV1 {
            key: "env".into(),
            value: Some("prod".into()),
        }];
        let out = merge_response_tags(Some(current), &add, &["team".to_string()]).unwrap();
        assert_eq!(out, add);
    }

    #[test]
    fn merge_response_tags_refuses_a_returned_tag_without_a_key() {
        let current = vec![ResourceTagsV1Response {
            key: None,
            value: Some("dev".into()),
        }];
        let err = merge_response_tags(Some(current), &[], &[])
            .unwrap_err()
            .to_string();
        assert!(err.contains("key"), "unexpected error: {err}");
    }

    fn pg_test_id() -> PgIdProperty {
        PgIdProperty::parse_str("a1a2a3a4-b1b2-c1c2-d1d2-e1e2e3e4e5e6").unwrap()
    }

    #[test]
    fn postgres_credentials_block_shows_a_sent_password_or_how_to_recover_it() {
        let lines = |block: String| -> Vec<String> {
            let lines: Vec<String> = block.lines().map(str::to_owned).collect();
            assert_eq!(lines.len(), 3, "{block}");
            lines[1..].to_vec()
        };
        let id = pg_test_id();
        assert_eq!(
            lines(postgres_credentials_block(
                Some("pg_user"),
                Some("s3cret"),
                None,
                Some(&id)
            )),
            ["  Username: pg_user", "  Password: s3cret"]
        );
        assert_eq!(
            lines(postgres_credentials_block(None, Some(""), None, None)),
            [format!("  Username: {ABSENT}"), "  Password: ".to_string()]
        );

        let connection_string = Some("postgresql://pg_user:s3cret@host:5432/postgres");
        for (connection_string, id, needle) in [
            (connection_string, Some(&id), "`password`"),
            (
                None,
                Some(&id),
                "clickhousectl cloud postgres reset-password --postgres \
                 a1a2a3a4-b1b2-c1c2-d1d2-e1e2e3e4e5e6 --generate",
            ),
            (
                None,
                None,
                "clickhousectl cloud postgres reset-password --postgres <ID_OR_NAME> --generate",
            ),
        ] {
            let block = postgres_credentials_block(Some("pg_user"), None, connection_string, id);
            assert!(block.starts_with("WARNING: "), "{block}");
            assert!(!block.contains("Password:"), "{block}");
            assert!(block.contains(needle), "{block}");
            assert_eq!(
                block.contains("reset-password"),
                connection_string.is_none(),
                "{block}"
            );
        }
    }

    #[test]
    fn absent_response_fields_render_as_a_dash() {
        let item = PostgresServiceListItem::default();
        assert_eq!(or_absent(item.name.as_deref()), ABSENT);
        assert_eq!(state_label(item.state.as_ref()), ABSENT);
        assert_eq!(enum_label(item.size.as_ref()), ABSENT);
    }

    fn filters(raw: &[&str]) -> Vec<PostgresListFilter> {
        raw.iter()
            .map(|f| parse_postgres_list_filter(f).expect("valid filter"))
            .collect()
    }

    #[test]
    fn apply_filter_does_not_match_absent_response_fields() {
        let absent = PostgresServiceListItem::default();
        for filter in [
            "region=us-east-1",
            "state=running",
            "name=my-pg",
            "provider=aws",
            "isPrimary=true",
            "isPrimary=false",
        ] {
            assert!(
                !apply_filter(&absent, &filters(&[filter])),
                "absent field must not match {filter}"
            );
        }

        let present = PostgresServiceListItem {
            region: Some("us-east-1".to_string()),
            state: Some(clickhouse_cloud_api::models::PgStateProperty::Running),
            name: Some("my-pg".to_string()),
            provider: Some(clickhouse_cloud_api::models::PgProvider::Aws),
            is_primary: Some(true),
            ..Default::default()
        };
        assert!(apply_filter(
            &present,
            &filters(&[
                "region=us-east-1",
                "state=running",
                "name=my-pg",
                "provider=aws",
                "isPrimary=true",
            ])
        ));
        assert!(!apply_filter(
            &present,
            &filters(&["region=us-east-1", "isPrimary=false"])
        ));
    }

    #[test]
    fn apply_filter_compares_enums_by_wire_value() {
        use clickhouse_cloud_api::models::{PgProvider, PgStateProperty};

        let state = |state| PostgresServiceListItem {
            state: Some(state),
            ..Default::default()
        };
        let provider = |provider| PostgresServiceListItem {
            provider: Some(provider),
            ..Default::default()
        };
        let hibernating = || PgStateProperty::Unknown("hibernating".to_string());
        for (item, filter, expected) in [
            (
                state(PgStateProperty::Restoring_backup),
                "state=restoring_backup",
                true,
            ),
            (
                state(PgStateProperty::Restoring_backup),
                "state=RESTORING_BACKUP",
                true,
            ),
            (
                state(PgStateProperty::Restoring_backup),
                "state=running",
                false,
            ),
            (state(hibernating()), "state=hibernating", true),
            (state(hibernating()), "state=running", false),
            (provider(PgProvider::Gcp), "provider=gcp", true),
            (provider(PgProvider::Gcp), "provider=GCP", true),
            (provider(PgProvider::Gcp), "provider=aws", false),
            (
                provider(PgProvider::Unknown("azure".to_string())),
                "provider=azure",
                true,
            ),
        ] {
            assert_eq!(
                apply_filter(&item, &filters(&[filter])),
                expected,
                "{filter}"
            );
        }
        assert!(apply_filter(&PostgresServiceListItem::default(), &[]));
    }
}
