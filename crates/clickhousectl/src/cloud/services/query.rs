use crate::backoff::Backoff;
use crate::cloud::client::{CloudClient, CloudError, Result as CloudResult, read_flag_file_bytes};
use crate::cloud::output::{CloudErrorCode, CloudErrorDetail, or_absent};
use crate::cloud::selectors::{CLICKHOUSE, ClickHouseSelector, ServiceSelection};
use crate::cloud::services::query_key::CallerKeyBinding;
use crate::cloud::shared::resolve_org_id;
use crate::failure::{self, ApiFailure, FailureKind, FailureStage, ProvisioningState};
use clickhouse_cloud_api::models::{
    Service, ServiceEndpoint, ServiceEndpointProtocol, ServiceState,
};
use std::{io::IsTerminal, time::Duration};

#[derive(Clone, Copy)]
struct QueryEndpointReadiness {
    timeout: Duration,
    initial_backoff: Duration,
    max_backoff: Duration,
}

const QUERY_ENDPOINT_READINESS: QueryEndpointReadiness = QueryEndpointReadiness {
    timeout: Duration::from_secs(120),
    initial_backoff: Duration::from_millis(200),
    max_backoff: Duration::from_secs(5),
};

fn query_endpoint_readiness() -> QueryEndpointReadiness {
    QueryEndpointReadiness {
        timeout: crate::timing::duration_override(
            crate::timing::QUERY_READINESS_TIMEOUT_ENV,
            QUERY_ENDPOINT_READINESS.timeout,
        ),
        ..QUERY_ENDPOINT_READINESS
    }
}

/// The service `selection` names and its ID: a name is matched in the service list,
/// so it needs no GET; an ID (from the flag or the pin) is fetched.
pub(super) async fn resolve_service(
    client: &CloudClient,
    org_id: &str,
    selection: ServiceSelection,
) -> CloudResult<(String, Service)> {
    let id = match selection {
        ServiceSelection::Name(name) => {
            let services = client.list_services(org_id).await?;
            let id = CLICKHOUSE.select(
                crate::cloud::client::Scope::Organization(org_id),
                &name,
                services
                    .iter()
                    .map(|service| (service.name.as_deref(), service.id.as_ref())),
            )?;
            let service = services
                .into_iter()
                .find(|service| {
                    service
                        .id
                        .as_ref()
                        .is_some_and(|candidate| candidate.to_string() == id)
                })
                .ok_or_else(|| CloudError::new("resolved service is missing from the list"))?;
            return Ok((id, service));
        }
        ServiceSelection::Id(id) => id,
    };
    let service = client.get_service(org_id, &id).await?;
    let id = service.id.map_or(id, |id| id.to_string());
    Ok((id, service))
}

pub(super) struct ServiceQueryOptions {
    pub(super) service: ClickHouseSelector,
    pub(super) query: Option<String>,
    pub(super) queries_file: Option<String>,
    pub(super) database: Option<String>,
    pub(super) format: Option<String>,
    pub(super) json: bool,

    pub(super) no_auto_enable: bool,
}

#[allow(clippy::too_many_arguments)]
async fn run_basic_service_query(
    client: &CloudClient,
    service_id: &str,
    key_id: &str,
    key_secret: &str,
    sql: &str,
    database: Option<&str>,
    format: &str,
    service_name: &str,
    confirmed_idle: bool,
) -> Result<reqwest::Response, QueryRequestError> {
    run_service_query_with_wake(service_name, confirmed_idle, |wake| {
        client.run_service_query(service_id, key_id, key_secret, sql, database, format, wake)
    })
    .await
}

/// Preserve an explicit pre-execution idle response when the following wake
/// attempt fails. A timeout alone never permits another SQL submission.
struct QueryRequestError {
    error: clickhouse_cloud_api::Error,
    wake_requested: bool,
}

impl QueryRequestError {
    fn into_cloud_error(self, client: &CloudClient, target: QueryTarget<'_>) -> CloudError {
        convert_query_error(
            client,
            self.error,
            QueryTarget {
                may_be_waking: target.may_be_waking || self.wake_requested,
                ..target
            },
        )
    }
}

async fn run_service_query_with_wake<F, Fut>(
    service_name: &str,
    confirmed_idle: bool,
    run: F,
) -> Result<reqwest::Response, QueryRequestError>
where
    F: Fn(bool) -> Fut,
    Fut: std::future::Future<Output = Result<reqwest::Response, clickhouse_cloud_api::Error>>,
{
    let waking_error = |error| QueryRequestError {
        error,
        wake_requested: true,
    };
    if confirmed_idle {
        eprint_waking_service(service_name);
        failure::note_retry();
        return run(true).await.map_err(waking_error);
    }

    match run(false).await {
        Err(clickhouse_cloud_api::Error::ServiceIdle) => {
            eprint_waking_service(service_name);
            failure::note_retry();
            run(true).await.map_err(waking_error)
        }
        other => other.map_err(|error| QueryRequestError {
            error,
            wake_requested: false,
        }),
    }
}

/// Kept separate from `Error::Api` so CLI-side readiness timeouts never
/// fabricate an `http_status` for telemetry.
#[derive(Debug)]
enum QueryReadinessError {
    TimedOut(Duration),
    Api(clickhouse_cloud_api::Error),
}

fn query_readiness_timeout_error(timeout: Duration) -> CloudError {
    CloudError::new(format!(
        "Query API endpoint did not become ready within {timeout:?}"
    ))
    .with_failure(ApiFailure::new(FailureKind::Timeout))
}

async fn wait_for_query_endpoint_readiness<T, F, Fut>(
    readiness: QueryEndpointReadiness,
    mut probe: F,
) -> Result<bool, QueryReadinessError>
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = Result<T, clickhouse_cloud_api::Error>>,
{
    let mut backoff = Backoff::new(readiness.initial_backoff, readiness.max_backoff)
        .with_deadline(tokio::time::Instant::now() + readiness.timeout);
    let mut waiting = false;

    loop {
        let remaining = backoff.remaining();
        if remaining.is_zero() {
            return Err(QueryReadinessError::TimedOut(readiness.timeout));
        }

        match tokio::time::timeout(remaining, probe()).await {
            Ok(Ok(_)) => return Ok(false),
            Ok(Err(clickhouse_cloud_api::Error::ServiceIdle)) => return Ok(true),
            Ok(Err(error)) if query_endpoint_readiness_error(&error) => {}
            Ok(Err(error)) => return Err(QueryReadinessError::Api(error)),
            Err(_) => return Err(QueryReadinessError::TimedOut(readiness.timeout)),
        }

        if backoff.expired() {
            return Err(QueryReadinessError::TimedOut(readiness.timeout));
        }
        if !waiting {
            eprintln!("Waiting for the Query API endpoint to become ready...");
            waiting = true;
        }
        failure::note_retry();
        tokio::time::sleep(backoff.next_delay()).await;
    }
}

#[allow(clippy::too_many_arguments)]
async fn run_just_provisioned_service_query(
    client: &CloudClient,
    key_id: &str,
    key_secret: &str,
    sql: &str,
    database: Option<&str>,
    format: &str,
    target: QueryTarget<'_>,
    readiness: QueryEndpointReadiness,
) -> CloudResult<reqwest::Response> {
    run_just_provisioned_service_query_or(
        client,
        key_id,
        key_secret,
        sql,
        database,
        format,
        target,
        readiness,
        query_readiness_timeout_error,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
async fn run_just_provisioned_service_query_or(
    client: &CloudClient,
    key_id: &str,
    key_secret: &str,
    sql: &str,
    database: Option<&str>,
    format: &str,
    target: QueryTarget<'_>,
    readiness: QueryEndpointReadiness,
    on_timeout: impl FnOnce(Duration) -> CloudError,
) -> CloudResult<reqwest::Response> {
    let confirmed_idle = wait_for_query_endpoint_readiness(readiness, || {
        client.run_service_query(
            target.service_id,
            key_id,
            key_secret,
            "SELECT 1",
            None,
            "TabSeparated",
            false,
        )
    })
    .await
    .map_err(|error| match error {
        QueryReadinessError::TimedOut(timeout) => on_timeout(timeout),
        QueryReadinessError::Api(error) => convert_query_error(client, error, target),
    })?;

    run_basic_service_query(
        client,
        target.service_id,
        key_id,
        key_secret,
        sql,
        database,
        format,
        target.service_name,
        confirmed_idle,
    )
    .await
    .map_err(|error| error.into_cloud_error(client, target))
}

/// True when the Query API rejected the endpoint/credential (`401`/`403`/`404`),
/// not the SQL itself (`Error::Sql` proves the endpoint is already usable).
fn query_endpoint_readiness_error(error: &clickhouse_cloud_api::Error) -> bool {
    matches!(
        error,
        clickhouse_cloud_api::Error::Api {
            status: 401 | 403 | 404,
            ..
        }
    )
}

/// Distinguish a 403 caused by an unbound key from one caused by missing SQL
/// privileges by probing with `SELECT 1`. If the probe succeeds, the endpoint
/// already accepts this key and rebinding cannot help; any probe failure falls
/// back to the normal bind path.
async fn statement_refused_by_usable_endpoint(
    client: &CloudClient,
    service_id: &str,
    key_id: &str,
    key_secret: &str,
    error: &clickhouse_cloud_api::Error,
) -> bool {
    matches!(error, clickhouse_cloud_api::Error::Api { status: 403, .. })
        && client
            .run_service_query(
                service_id,
                key_id,
                key_secret,
                "SELECT 1",
                None,
                "TabSeparated",
                false,
            )
            .await
            .is_ok()
}

fn refused_query_provisioning_error(
    service_id: &str,
    rejection: &clickhouse_cloud_api::Error,
) -> CloudError {
    CloudError::new(format!(
        "the authenticated API key cannot use the Query API endpoint for service {service_id}, \
         and --no-auto-enable prevents binding it to the endpoint"
    ))
    .with_failure(failure::classify_api_error(rejection))
}

pub(super) async fn service_query(
    client: &CloudClient,
    options: ServiceQueryOptions,
) -> CloudResult<()> {
    // Measure query failure duration from here rather than process start.
    failure::start_span();

    let sql = read_query_sql(options.query.as_deref(), options.queries_file.as_deref())
        .map_err(|error| error.at_stage(FailureStage::SqlInput))?;
    // A missing selection is a usage error before any request.
    let selection = options
        .service
        .selection(client)
        .map_err(|error| error.at_stage(FailureStage::ServiceResolution))?;
    let org_id = resolve_org_id(client)
        .await
        .map_err(|error| error.at_stage(FailureStage::OrgResolution))?;
    let (service_id, service) = resolve_service(client, &org_id, selection)
        .await
        .map_err(|error| error.at_stage(FailureStage::ServiceResolution))?;
    let service_name = or_absent(service.name.as_deref());
    let native = native_secure_endpoint(service.endpoints.as_deref());
    let target = QueryTarget {
        service_name: &service_name,
        service_id: &service_id,
        org_id: &org_id,
        native: native.as_ref(),
        may_be_waking: matches!(
            service.state,
            Some(ServiceState::Idle | ServiceState::Awaking)
        ),
    };

    crate::cloud::services::query_key::retire_legacy_query_key_record(&service_id, &org_id);

    let format = options.format.unwrap_or_else(|| {
        if options.json {
            "JSONEachRow".to_string()
        } else {
            default_query_format()
        }
    });

    // `at_stage` is first-write-wins, so `QueryRequest` acts as a fallback for
    // failures not already attributed to a narrower stage (e.g. `Whoami`, `EndpointGet`).
    let response = if client.is_bearer_auth() {
        // OAuth tokens are read-only, so endpoint auto-binding is skipped.
        failure::set_provisioning_state(ProvisioningState::Bearer);
        let run = |wake: bool| {
            client.run_service_query_bearer(
                &service_id,
                &sql,
                options.database.as_deref(),
                &format,
                wake,
            )
        };
        run_service_query_with_wake(&service_name, false, run)
            .await
            .map_err(|error| {
                error
                    .into_cloud_error(client, target)
                    .at_stage(FailureStage::QueryRequest)
            })?
    } else {
        let convert = |error: QueryRequestError| error.into_cloud_error(client, target);
        let result = {
            failure::set_provisioning_state(ProvisioningState::ManagementKey);
            let (key_id, key_secret) = client.basic_auth_credentials().ok_or_else(|| {
                CloudError::new("API key credentials are unavailable")
                    .at_stage(FailureStage::QueryRequest)
            })?;
            match run_basic_service_query(
                client,
                &service_id,
                key_id,
                key_secret,
                &sql,
                options.database.as_deref(),
                &format,
                &service_name,
                false,
            )
            .await
            {
                Err(error)
                    if query_endpoint_readiness_error(&error.error)
                        && !statement_refused_by_usable_endpoint(
                            client,
                            &service_id,
                            key_id,
                            key_secret,
                            &error.error,
                        )
                        .await =>
                {
                    if options.no_auto_enable {
                        failure::set_provisioning_state(ProvisioningState::Refused);
                        return Err(refused_query_provisioning_error(&service_id, &error.error)
                            .at_stage(FailureStage::QueryRequest));
                    }
                    eprintln!(
                        "Binding the authenticated API key to the Query API endpoint for \
                         service '{}'...",
                        service_name
                    );
                    failure::set_provisioning_state(ProvisioningState::Provisioning);
                    let binding = crate::cloud::services::query_key::bind_caller_query_key(
                        client,
                        &org_id,
                        &service_id,
                    )
                    .await
                    .map_err(|error| error.at_stage(FailureStage::QueryRequest))?;
                    match binding {
                        CallerKeyBinding::Bound => {
                            run_just_provisioned_service_query(
                                client,
                                key_id,
                                key_secret,
                                &sql,
                                options.database.as_deref(),
                                &format,
                                target,
                                query_endpoint_readiness(),
                            )
                            .await
                        }
                        // No write was made, but a concurrent run may have just bound the key;
                        // still wait out the readiness window before reporting it as rejected.
                        CallerKeyBinding::AlreadyBound { caller_uuid } => {
                            failure::set_provisioning_state(ProvisioningState::ManagementKey);
                            run_just_provisioned_service_query_or(
                                client,
                                key_id,
                                key_secret,
                                &sql,
                                options.database.as_deref(),
                                &format,
                                target,
                                query_endpoint_readiness(),
                                |waited| {
                                    crate::cloud::services::query_key::bound_caller_key_rejected_error(
                                        &service_id,
                                        &org_id,
                                        &caller_uuid,
                                        waited,
                                    )
                                    .at_stage(FailureStage::EndpointGet)
                                },
                            )
                            .await
                        }
                    }
                }
                other => other.map_err(convert),
            }
        };
        result.map_err(|error| error.at_stage(FailureStage::QueryRequest))?
    };

    use futures_util::StreamExt;
    use std::io::Write as _;
    let mut stream = response.bytes_stream();
    let mut handle = crate::stdout::stdout();
    let mut byte_count = 0;
    let mut last_byte = None;
    let stream_failure = |error: CloudError| error.at_stage(FailureStage::ResponseStream);
    while let Some(chunk) = stream.next().await {
        let bytes = chunk.map_err(|error| {
            stream_failure(
                CloudError::new(format!("Failed to read query response: {error}"))
                    .with_failure(ApiFailure::new(FailureKind::Transport)),
            )
        })?;
        handle
            .write_all(&bytes)
            .map_err(|error| stream_failure(CloudError::from(error)))?;
        byte_count += bytes.len();
        if let Some(last) = bytes.last() {
            last_byte = Some(*last);
        }
    }
    match query_output_completion(&format, byte_count, last_byte) {
        QueryOutputCompletion::None => {}
        QueryOutputCompletion::Newline => handle
            .write_all(b"\n")
            .map_err(|error| stream_failure(CloudError::from(error)))?,
        QueryOutputCompletion::Acknowledge => eprintln!("OK"),
    }
    handle
        .flush()
        .map_err(|error| stream_failure(CloudError::from(error)))?;
    Ok(())
}

#[derive(Debug, PartialEq, Eq)]
enum QueryOutputCompletion {
    None,
    Newline,
    Acknowledge,
}

fn query_output_completion(
    format: &str,
    byte_count: usize,
    last_byte: Option<u8>,
) -> QueryOutputCompletion {
    if byte_count == 0 {
        return QueryOutputCompletion::Acknowledge;
    }
    if query_format_uses_text_lines(format) && last_byte != Some(b'\n') {
        QueryOutputCompletion::Newline
    } else {
        QueryOutputCompletion::None
    }
}

fn query_format_uses_text_lines(format: &str) -> bool {
    matches!(
        format.to_ascii_lowercase().as_str(),
        "jsoneachrow" | "prettycompact" | "tabseparated"
    )
}

fn eprint_waking_service(service_name: &str) {
    eprintln!("Service '{service_name}' is idle; waking it (this may take a minute)...");
}

/// Complete `nativesecure` endpoint (both host and port present in the API response).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct NativeEndpoint {
    pub(super) host: String,
    pub(super) port: i64,
}

#[derive(Debug, Clone, Copy)]
struct QueryTarget<'a> {
    service_name: &'a str,
    service_id: &'a str,
    org_id: &'a str,
    native: Option<&'a NativeEndpoint>,
    /// An idle/awaking service lookup, or an explicit pre-execution idle
    /// response followed by a wake request. Neither proves the SQL did not run.
    may_be_waking: bool,
}

pub(super) fn native_secure_endpoint(
    endpoints: Option<&[ServiceEndpoint]>,
) -> Option<NativeEndpoint> {
    endpoints?.iter().find_map(|endpoint| {
        if endpoint.protocol != Some(ServiceEndpointProtocol::Nativesecure) {
            return None;
        }
        Some(NativeEndpoint {
            host: endpoint.host.clone()?,
            port: endpoint.port?,
        })
    })
}

/// Keep `--query` a literal placeholder so user SQL is never echoed into errors.
#[cfg(unix)]
fn native_client_command(target: QueryTarget<'_>) -> String {
    format!(
        "clickhousectl cloud clickhouse client --clickhouse {} --org {} --query '<your SQL>'",
        target.service_id, target.org_id
    )
}

fn query_timeout_error(target: QueryTarget<'_>) -> CloudError {
    let details = if target.may_be_waking {
        let command = format!(
            "clickhousectl cloud clickhouse get --clickhouse {} --org {}",
            target.service_id, target.org_id
        );
        let message = format!(
            "the query timed out and service '{}' may still be waking; it was idle or awaking \
             before the query attempt.\nThe statement may already have executed or may still be \
             running; it was not retried after the timeout.\nCheck the service state with \
             `{command}`. Once it is running, verify the statement's outcome before deciding \
             whether it is safe to run again.",
            target.service_name
        );
        CloudErrorDetail {
            command: Some(command),
            ..CloudErrorDetail::new(CloudErrorCode::QueryTimeout, message)
        }
    } else {
        #[cfg(unix)]
        {
            let command = native_client_command(target);
            let message = format!(
                "the query timed out at the Query API gateway, which stops waiting after about 30 \
                 seconds.\nThe statement may still be running on the service or may already have \
                 completed; check `SELECT query_id, elapsed FROM system.processes` and verify its \
                 outcome before running it again.\n\nHint: run long statements over the native \
                 protocol instead. Install ClickHouse 25.12 or newer with\n  clickhousectl local use \
                 latest\nthen rerun the query with\n  {command}\nIt signs in as your Cloud user \
                 through a browser; no password is needed."
            );
            CloudErrorDetail {
                code: CloudErrorCode::QueryTimeout,
                message,
                host: target.native.map(|native| native.host.clone()),
                port: target.native.map(|native| native.port),
                command: Some(command),
                api_key_id: None,
            }
        }
        #[cfg(not(unix))]
        {
            let message = "the query timed out at the Query API gateway, which stops waiting after \
                 about 30 seconds.\nThe statement may still be running on the service or may already \
                 have completed; check `SELECT query_id, elapsed FROM system.processes` and verify \
                 its outcome before running it again.\n\nHint: run long statements over the native \
                 protocol from Linux, macOS, or WSL instead."
                .to_string();
            CloudErrorDetail {
                code: CloudErrorCode::QueryTimeout,
                message,
                host: target.native.map(|native| native.host.clone()),
                port: target.native.map(|native| native.port),
                command: None,
                api_key_id: None,
            }
        }
    };

    CloudError::new(details.message.clone())
        .with_failure(failure::classify_api_error(
            &clickhouse_cloud_api::Error::QueryTimeout,
        ))
        .with_details(details)
}

fn convert_query_error(
    client: &CloudClient,
    error: clickhouse_cloud_api::Error,
    target: QueryTarget<'_>,
) -> CloudError {
    match error {
        clickhouse_cloud_api::Error::ServiceStopped => CloudError::new(format!(
            "service '{}' is stopped; start it with `clickhousectl cloud clickhouse start --clickhouse {} --org {}` and retry",
            target.service_name, target.service_id, target.org_id
        ))
        .with_failure(ApiFailure::new(FailureKind::ServiceStopped)),
        clickhouse_cloud_api::Error::QueryTimeout => query_timeout_error(target),
        clickhouse_cloud_api::Error::Sql { ref code, .. }
            if client.is_bearer_auth() && is_readonly_sql_error(code) =>
        {
            let mut error = client.convert_error(error);
            let searched = crate::cloud::credentials::no_key_search_dir();
            error
                .message
                .push_str(&oauth_readonly_sql_hint(searched.as_deref()));
            error
        }
        other => client.convert_error(other),
    }
}

/// ClickHouse error 164 (`READONLY`): the statement needs write access.
fn is_readonly_sql_error(code: &str) -> bool {
    matches!(code.trim(), "164" | "READONLY")
}

/// Hint for read-only OAuth SQL failures. `searched` is `None` when a project
/// was found or named, in which case the cwd search-path claim is omitted.
fn oauth_readonly_sql_hint(searched: Option<&str>) -> String {
    match searched {
        Some(dir) => format!(
            "\nRan on the read-only OAuth login: no API key in {dir} or above.\n\
             If you already requested a key, it is active only in the project it was requested \
             from: cd there and rerun.\n\
             If not, SQL writes need one: `clickhousectl cloud access request` (see \
             `cloud access --help`)."
        ),
        None => "\nRan on the read-only OAuth login: no API key in this directory or above.\n\
                 SQL writes need a key: `clickhousectl cloud access request` (see \
                 `cloud access --help`)."
            .to_string(),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StdinInput {
    Terminal,
    Empty,
    Pending,
}

const INLINE_QUERY_WITH_STDIN_ERROR: &str = "--query cannot be combined with SQL or data on stdin. \
     The Query API sends one request body, so redirected data is never read. Pipe the statement \
     and its data together on stdin instead: \
     printf 'INSERT INTO t FORMAT CSV\\n' | cat - data.csv | clickhousectl cloud clickhouse query \
     --clickhouse <ID_OR_NAME>. Or read a whole statement from stdin with --queries-file -.";

fn inline_query_conflicts_with_stdin(inline: Option<&str>, stdin: StdinInput) -> bool {
    inline.is_some() && matches!(stdin, StdinInput::Pending)
}

/// Bounded wait for a piped producer (e.g. `cat data.csv | ... --query ...`)
/// to write its first byte without hanging harnesses that leave stdin open and
/// empty (CI/agents). Files, `/dev/null`, closed pipes, and ready pipes return immediately.
const STDIN_FIRST_BYTE_TIMEOUT_MS: u32 = 250;

/// Peek stdin without consuming bytes (left buffered for later reads) or blocking on a TTY.
fn stdin_input() -> StdinInput {
    use std::io::BufRead as _;

    if std::io::stdin().is_terminal() {
        return StdinInput::Terminal;
    }

    if !stdin_becomes_readable(STDIN_FIRST_BYTE_TIMEOUT_MS) {
        return StdinInput::Empty;
    }

    match std::io::stdin().lock().fill_buf() {
        Ok(buffered) if !buffered.is_empty() => StdinInput::Pending,
        _ => StdinInput::Empty,
    }
}

#[cfg(unix)]
fn stdin_becomes_readable(timeout_ms: u32) -> bool {
    fd_becomes_readable(libc::STDIN_FILENO, timeout_ms as libc::c_int)
}

/// True if `fd` becomes readable within `timeout_ms`. Treats `POLLHUP` alone
/// and `poll` errors/interrupts as empty (fail-open so valid runs are not blocked).
#[cfg(unix)]
fn fd_becomes_readable(fd: libc::c_int, timeout_ms: libc::c_int) -> bool {
    let mut poll_fd = libc::pollfd {
        fd,
        events: libc::POLLIN,
        revents: 0,
    };
    // SAFETY: `poll_fd` is a valid, initialized `pollfd` and `nfds` matches its length (1).
    let ready = unsafe { libc::poll(&mut poll_fd, 1, timeout_ms) };
    ready > 0 && poll_fd.revents & libc::POLLIN != 0
}

#[cfg(windows)]
fn stdin_becomes_readable(timeout_ms: u32) -> bool {
    use std::os::windows::io::AsRawHandle;

    handle_becomes_readable(std::io::stdin().as_raw_handle(), timeout_ms)
}

#[cfg(windows)]
fn handle_becomes_readable(handle: std::os::windows::io::RawHandle, timeout_ms: u32) -> bool {
    use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_TYPE_DISK, FILE_TYPE_PIPE, FILE_TYPE_REMOTE, GetFileType,
    };
    use windows_sys::Win32::System::Pipes::PeekNamedPipe;

    const POLL_INTERVAL: Duration = Duration::from_millis(10);

    if handle.is_null() || handle == INVALID_HANDLE_VALUE {
        return false;
    }

    // SAFETY: `handle` is a live OS handle; `GetFileType` only inspects handle
    // metadata without reading or transferring ownership. Mask `FILE_TYPE_REMOTE`
    // so the reserved flag bit cannot hide the underlying file type.
    match unsafe { GetFileType(handle) } & !FILE_TYPE_REMOTE {
        // Regular file redirected to stdin: `fill_buf` will not block.
        FILE_TYPE_DISK => true,
        // Anonymous/named pipes (and Win32 sockets, which also report
        // `FILE_TYPE_PIPE` and fail open when `PeekNamedPipe` returns 0).
        FILE_TYPE_PIPE => {
            let deadline = std::time::Instant::now() + Duration::from_millis(u64::from(timeout_ms));
            loop {
                let mut total_bytes_avail: u32 = 0;
                // SAFETY: `handle` is a valid handle, the buffer pointer is
                // null with length 0 so no data is copied, and `total_bytes_avail`
                // is a valid, properly aligned out-parameter.
                let ok = unsafe {
                    PeekNamedPipe(
                        handle,
                        std::ptr::null_mut(),
                        0,
                        std::ptr::null_mut(),
                        &mut total_bytes_avail,
                        std::ptr::null_mut(),
                    )
                };
                if ok == 0 {
                    return false;
                }
                if total_bytes_avail > 0 {
                    return true;
                }
                let now = std::time::Instant::now();
                if now >= deadline {
                    return false;
                }
                std::thread::sleep(POLL_INTERVAL.min(deadline - now));
            }
        }
        // Character devices (e.g. NUL), unknown/invalid handles, or other types.
        _ => false,
    }
}

#[cfg(not(any(unix, windows)))]
fn stdin_becomes_readable(_timeout_ms: u32) -> bool {
    false
}

/// Runs before service lookup, so the native-client fallback uses a `<ID_OR_NAME>` placeholder.
fn decode_query_sql(bytes: Vec<u8>, source: &str) -> CloudResult<String> {
    String::from_utf8(bytes).map_err(|_| {
        #[cfg(unix)]
        let message = format!(
            concat!(
                "SQL from {} is not valid UTF-8. The Query API accepts only UTF-8 SQL ",
                "and text-format data; use the native protocol for binary formats such as ",
                "RowBinary or Native, and for bulk input. Install ClickHouse 25.12 or newer ",
                "with `clickhousectl local use latest`, then stream the data with:\n  ",
                "clickhousectl cloud clickhouse client --clickhouse <ID_OR_NAME> --query ",
                "'INSERT INTO <table> FORMAT RowBinary' < <data-file>\n",
                "It signs in as your Cloud user through a browser; no password is needed."
            ),
            source
        );
        #[cfg(not(unix))]
        let message = format!(
            concat!(
                "SQL from {} is not valid UTF-8. The Query API accepts only UTF-8 SQL ",
                "and text-format data; use the native protocol from Linux, macOS, or WSL ",
                "for binary formats such as RowBinary or Native, and for bulk input."
            ),
            source
        );
        CloudError::new(message).with_failure(ApiFailure::new(FailureKind::Io))
    })
}

fn read_query_sql(inline: Option<&str>, queries_file: Option<&str>) -> CloudResult<String> {
    use std::io::Read as _;

    if let Some(query) = inline {
        if query.trim().is_empty() {
            return Err(CloudError::usage("--query was empty"));
        }
        if inline_query_conflicts_with_stdin(inline, stdin_input()) {
            return Err(CloudError::usage(INLINE_QUERY_WITH_STDIN_ERROR));
        }
        return Ok(query.to_string());
    }

    if let Some(path) = queries_file {
        let (bytes, source) = if path == "-" {
            let mut bytes = Vec::new();
            std::io::stdin().read_to_end(&mut bytes)?;
            (bytes, "stdin".to_string())
        } else {
            (
                read_flag_file_bytes("--queries-file", path)?,
                format!("queries file '{}'", path),
            )
        };
        let content = decode_query_sql(bytes, &source)?;
        if content.trim().is_empty() {
            return Err(CloudError::usage("queries file was empty"));
        }
        return Ok(content);
    }

    if std::io::stdin().is_terminal() {
        return Err(CloudError::usage(
            "no SQL provided. Pass --query, --queries-file, or pipe SQL on stdin.",
        ));
    }

    let mut bytes = Vec::new();
    std::io::stdin().read_to_end(&mut bytes)?;
    let content = decode_query_sql(bytes, "stdin")?;
    if content.trim().is_empty() {
        return Err(CloudError::usage("no SQL received on stdin"));
    }
    Ok(content)
}

fn default_query_format() -> String {
    if std::io::stdout().is_terminal() {
        "PrettyCompact".to_string()
    } else {
        "TabSeparated".to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cloud::client::CloudErrorKind;

    #[test]
    fn empty_sql_is_a_usage_error_and_an_unreadable_file_is_io() {
        let directory = tempfile::tempdir().unwrap();
        let empty = directory.path().join("empty.sql");
        std::fs::write(&empty, " \n").unwrap();
        for error in [
            read_query_sql(Some(" "), None).unwrap_err(),
            read_query_sql(None, empty.to_str()).unwrap_err(),
        ] {
            assert_eq!(error.kind, CloudErrorKind::Usage, "{error}");
        }

        let missing = directory.path().join("missing.sql");
        let error = read_query_sql(None, missing.to_str()).unwrap_err();
        assert_eq!(error.kind, CloudErrorKind::Generic);
        assert!(error.message.contains("--queries-file"), "{error}");
        assert!(error.message.contains(missing.to_str().unwrap()), "{error}");
        assert_eq!(
            error.failure.map(|failure| failure.kind),
            Some(FailureKind::Io)
        );
    }

    #[tokio::test]
    async fn no_selected_service_is_a_usage_error_before_any_request() {
        let server = wiremock::MockServer::start().await;
        let client = CloudClient::for_tests(&server.uri(), None);
        let options = ServiceQueryOptions {
            service: ClickHouseSelector::default(),
            query: Some("select 1".into()),
            queries_file: None,
            database: None,
            format: None,
            json: false,
            no_auto_enable: false,
        };
        let error = service_query(&client, options).await.unwrap_err();
        assert_eq!(error.kind, CloudErrorKind::Usage);
        assert!(error.message.contains("--clickhouse"), "{error}");
        assert!(server.received_requests().await.unwrap().is_empty());
    }

    #[test]
    fn query_output_completion_acknowledges_empty_responses() {
        assert_eq!(
            query_output_completion("TabSeparated", 0, None),
            QueryOutputCompletion::Acknowledge
        );
        assert_eq!(
            query_output_completion("RowBinary", 0, None),
            QueryOutputCompletion::Acknowledge
        );
    }

    #[test]
    fn query_output_completion_adds_only_a_missing_text_newline() {
        for format in ["TabSeparated", "PrettyCompact", "JSONEachRow"] {
            assert_eq!(
                query_output_completion(format, 2, Some(b'K')),
                QueryOutputCompletion::Newline
            );
        }
        assert_eq!(
            query_output_completion("JSONEachRow", 2, Some(b'\n')),
            QueryOutputCompletion::None
        );
    }

    #[test]
    fn query_output_completion_preserves_exact_and_binary_bodies() {
        for format in [
            "Template",
            "Buffers",
            "BSONEachRow",
            "RowBinary",
            "Native",
            "Parquet",
            "ArrowStream",
            "MsgPack",
        ] {
            assert_eq!(
                query_output_completion(format, 3, Some(0)),
                QueryOutputCompletion::None
            );
        }
    }

    #[test]
    fn query_readiness_is_only_auth_or_generic_not_found() {
        for status in [401, 403, 404] {
            assert!(query_endpoint_readiness_error(
                &clickhouse_cloud_api::Error::Api {
                    status,
                    message: "rejected".into(),
                }
            ));
        }
        for status in [400, 408, 429, 500] {
            assert!(!query_endpoint_readiness_error(
                &clickhouse_cloud_api::Error::Api {
                    status,
                    message: "query failed".into(),
                }
            ));
        }
        assert!(!query_endpoint_readiness_error(
            &clickhouse_cloud_api::Error::Sql {
                status: 404,
                code: "60".into(),
                details: "Unknown table".into(),
            }
        ));
        assert!(!query_endpoint_readiness_error(
            &clickhouse_cloud_api::Error::ServiceStopped
        ));
    }

    #[tokio::test]
    async fn query_does_not_provision_or_retry_transport_errors() {
        let transport_error = reqwest::Client::new()
            .get("not a url")
            .send()
            .await
            .unwrap_err();
        assert!(!query_endpoint_readiness_error(
            &clickhouse_cloud_api::Error::Http(transport_error)
        ));
    }

    #[tokio::test]
    async fn query_readiness_deadline_bounds_a_stalled_attempt() {
        let readiness = QueryEndpointReadiness {
            timeout: Duration::from_millis(10),
            initial_backoff: Duration::ZERO,
            max_backoff: Duration::ZERO,
        };
        let result = tokio::time::timeout(
            Duration::from_secs(1),
            wait_for_query_endpoint_readiness(readiness, || {
                std::future::pending::<Result<(), clickhouse_cloud_api::Error>>()
            }),
        )
        .await
        .expect("stalled attempt exceeded the test guard");

        assert_query_readiness_timeout(result, readiness.timeout);
    }

    #[tokio::test]
    async fn query_readiness_exhaustion_is_not_an_auth_error() {
        use std::sync::{
            Arc,
            atomic::{AtomicUsize, Ordering},
        };

        let readiness = QueryEndpointReadiness {
            timeout: Duration::from_millis(20),
            initial_backoff: Duration::from_millis(20),
            max_backoff: Duration::from_millis(20),
        };
        let attempts = Arc::new(AtomicUsize::new(0));
        let probe_attempts = Arc::clone(&attempts);
        let result = tokio::time::timeout(
            Duration::from_secs(1),
            wait_for_query_endpoint_readiness(readiness, move || {
                probe_attempts.fetch_add(1, Ordering::SeqCst);
                std::future::ready(Err::<(), _>(clickhouse_cloud_api::Error::Api {
                    status: 401,
                    message: "query endpoint is not ready".into(),
                }))
            }),
        )
        .await
        .expect("readiness retries exceeded the test guard");

        assert_eq!(attempts.load(Ordering::SeqCst), 1);
        assert_query_readiness_timeout(result, readiness.timeout);
    }

    fn assert_query_readiness_timeout<T>(
        result: Result<T, QueryReadinessError>,
        timeout: Duration,
    ) {
        let elapsed = match result {
            Err(QueryReadinessError::TimedOut(elapsed)) => elapsed,
            Err(QueryReadinessError::Api(error)) => panic!("expected the deadline, got {error}"),
            Ok(_) => panic!("readiness should time out"),
        };
        assert_eq!(elapsed, timeout);
        let converted = query_readiness_timeout_error(elapsed);

        assert_eq!(
            converted.kind,
            crate::cloud::client::CloudErrorKind::Generic
        );
        assert!(
            converted.message.contains(&format!("{timeout:?}")),
            "{}",
            converted.message
        );
        assert_eq!(
            converted.failure,
            Some(ApiFailure::new(FailureKind::Timeout))
        );
    }

    fn test_query_target(native: Option<&NativeEndpoint>) -> QueryTarget<'_> {
        QueryTarget {
            service_name: "demo",
            service_id: "svc-1",
            org_id: "org-1",
            native,
            may_be_waking: false,
        }
    }

    #[test]
    fn native_secure_endpoint_picks_the_native_protocol_endpoint() {
        let endpoints = vec![
            ServiceEndpoint {
                host: Some("demo.gcp.clickhouse.cloud".into()),
                port: Some(8443),
                protocol: Some(ServiceEndpointProtocol::Https),
                username: None,
            },
            ServiceEndpoint {
                host: Some("demo.gcp.clickhouse.cloud".into()),
                port: Some(9440),
                protocol: Some(ServiceEndpointProtocol::Nativesecure),
                username: Some("default".into()),
            },
        ];
        assert_eq!(
            native_secure_endpoint(Some(&endpoints)),
            Some(NativeEndpoint {
                host: "demo.gcp.clickhouse.cloud".into(),
                port: 9440,
            })
        );
    }

    #[test]
    fn native_secure_endpoint_is_absent_when_the_response_is_incomplete() {
        assert_eq!(native_secure_endpoint(None), None);
        assert_eq!(native_secure_endpoint(Some(&[])), None);
        assert_eq!(
            native_secure_endpoint(Some(&[ServiceEndpoint {
                host: Some("demo.clickhouse.cloud".into()),
                port: Some(8443),
                protocol: Some(ServiceEndpointProtocol::Https),
                username: None,
            }])),
            None
        );
        for partial in [
            ServiceEndpoint {
                host: Some("demo.clickhouse.cloud".into()),
                port: None,
                protocol: Some(ServiceEndpointProtocol::Nativesecure),
                username: None,
            },
            ServiceEndpoint {
                host: None,
                port: Some(9440),
                protocol: Some(ServiceEndpointProtocol::Nativesecure),
                username: None,
            },
            ServiceEndpoint {
                host: Some("demo.clickhouse.cloud".into()),
                port: Some(9440),
                protocol: None,
                username: None,
            },
        ] {
            assert_eq!(
                native_secure_endpoint(Some(std::slice::from_ref(&partial))),
                None
            );
        }
    }

    #[cfg(unix)]
    #[test]
    fn query_timeout_error_hints_cloud_service_client() {
        let native = NativeEndpoint {
            host: "demo.gcp.clickhouse.cloud".into(),
            port: 9440,
        };
        for native in [Some(&native), None] {
            let error = query_timeout_error(test_query_target(native));

            assert_eq!(error.kind, crate::cloud::client::CloudErrorKind::Generic);
            assert_eq!(
                error.failure,
                Some(ApiFailure::with_status(FailureKind::Timeout, 500))
            );

            let details = error.details.as_deref().expect("json details");
            assert_eq!(details.code, CloudErrorCode::QueryTimeout);
            assert_eq!(details.message, error.message);
            assert_eq!(details.host.as_deref(), native.map(|n| n.host.as_str()));
            assert_eq!(details.port, native.map(|n| n.port));

            let command = details.command.as_deref().expect("suggested command");
            assert!(error.message.contains(command), "{}", error.message);
            let argv = shlex::split(command).expect("shell-quoted command");
            assert_eq!(argv[0], "clickhousectl");
            let cli = <crate::cli::Cli as clap::Parser>::try_parse_from(&argv)
                .unwrap_or_else(|e| panic!("{command}: {e}"));
            let crate::cli::Commands::Cloud(cloud) = cli.command else {
                panic!("expected a cloud command: {command}");
            };
            let cloud = *cloud;
            assert_eq!(cloud.org.as_deref(), Some("org-1"));
            let crate::cloud::cli::CloudCommands::Service {
                command: crate::cloud::cli::ServiceCommands::Client(args),
            } = cloud.command
            else {
                panic!("expected `cloud clickhouse client`: {command}");
            };
            assert_eq!(args.service.clickhouse.as_deref(), Some("svc-1"));
            assert_eq!(args.query, ["<your SQL>"]);
            assert!(args.args.is_empty());
        }
    }

    #[cfg(not(unix))]
    #[test]
    fn query_timeout_error_omits_unix_only_client_command_on_windows() {
        let native = NativeEndpoint {
            host: "demo.gcp.clickhouse.cloud".into(),
            port: 9440,
        };
        for native in [Some(&native), None] {
            let error = query_timeout_error(test_query_target(native));
            assert_eq!(error.kind, crate::cloud::client::CloudErrorKind::Generic);
            assert_eq!(
                error.failure,
                Some(ApiFailure::with_status(FailureKind::Timeout, 500))
            );
            let details = error.details.as_deref().expect("json details");
            assert_eq!(details.code, CloudErrorCode::QueryTimeout);
            assert_eq!(details.host.as_deref(), native.map(|n| n.host.as_str()));
            assert_eq!(details.port, native.map(|n| n.port));
            assert!(details.command.is_none());
            assert!(!error.message.contains("local use"));
            assert!(!error.message.contains("cloud clickhouse client"));
        }
    }

    #[test]
    fn query_timeout_after_wake_retains_structural_classification() {
        let client = CloudClient::new(
            Some("test-key"),
            Some("test-secret"),
            Some("https://api.example.com/v1"),
        )
        .unwrap();
        let error = QueryRequestError {
            error: clickhouse_cloud_api::Error::QueryTimeout,
            wake_requested: true,
        }
        .into_cloud_error(&client, test_query_target(None));
        assert_eq!(error.kind, crate::cloud::client::CloudErrorKind::Generic);
        assert_eq!(
            error.failure,
            Some(ApiFailure::with_status(FailureKind::Timeout, 500))
        );
        let details = error.details.as_deref().unwrap();
        assert_eq!(details.code, CloudErrorCode::QueryTimeout);
        assert_eq!(details.message, error.message);
        assert_eq!(
            details.command.as_deref(),
            Some("clickhousectl cloud clickhouse get --clickhouse svc-1 --org org-1")
        );
        assert!(details.host.is_none());
        assert!(details.port.is_none());

        for status in [401, 403, 500] {
            let error = QueryRequestError {
                error: clickhouse_cloud_api::Error::Api {
                    status,
                    message: "unrelated failure".into(),
                },
                wake_requested: true,
            }
            .into_cloud_error(&client, test_query_target(None));
            let plain = client.convert_error(clickhouse_cloud_api::Error::Api {
                status,
                message: "unrelated failure".into(),
            });
            assert_eq!(error.message, plain.message);
            assert!(error.details.is_none());
            assert_eq!(error.failure.unwrap().http_status, Some(status));
            assert_eq!(error.kind, plain.kind);
        }
    }

    #[test]
    fn query_errors_carry_their_structural_classification() {
        let client = CloudClient::new(
            Some("test-key"),
            Some("test-secret"),
            Some("https://api.example.com/v1"),
        )
        .unwrap();

        let stopped = convert_query_error(
            &client,
            clickhouse_cloud_api::Error::ServiceStopped,
            test_query_target(None),
        );
        assert!(stopped.message.contains("'demo'"), "{stopped}");
        assert!(
            stopped
                .message
                .contains("`clickhousectl cloud clickhouse start --clickhouse svc-1 --org org-1`"),
            "{stopped}"
        );
        assert_eq!(
            stopped.failure,
            Some(ApiFailure::new(FailureKind::ServiceStopped))
        );

        let sql = convert_query_error(
            &client,
            clickhouse_cloud_api::Error::Sql {
                status: 400,
                code: "62".into(),
                details: "Syntax error".into(),
            },
            test_query_target(None),
        );
        assert_eq!(
            sql.failure,
            Some(ApiFailure::with_status(FailureKind::SqlError, 400))
        );

        for status in [401, 403, 404] {
            let refused = refused_query_provisioning_error(
                "svc-1",
                &clickhouse_cloud_api::Error::Api {
                    status,
                    message: "rejected".into(),
                },
            );
            assert!(refused.message.contains("--no-auto-enable"), "{refused}");
            assert_eq!(refused.kind, crate::cloud::client::CloudErrorKind::Generic);
            assert_eq!(
                refused.failure,
                Some(ApiFailure::with_status(FailureKind::Http4xx, status)),
                "status {status}"
            );
        }
    }

    #[test]
    fn readonly_sql_hint_names_the_directory_searched_and_points_back_to_the_project() {
        assert_eq!(
            oauth_readonly_sql_hint(Some("/work/dir")),
            "\nRan on the read-only OAuth login: no API key in /work/dir or above.\n\
             If you already requested a key, it is active only in the project it was requested \
             from: cd there and rerun.\n\
             If not, SQL writes need one: `clickhousectl cloud access request` (see \
             `cloud access --help`)."
        );
        assert!(
            oauth_readonly_sql_hint(Some("this directory"))
                .starts_with("\nRan on the read-only OAuth login: no API key in this directory or above.\nIf you already requested a key")
        );
        assert_eq!(
            oauth_readonly_sql_hint(None),
            "\nRan on the read-only OAuth login: no API key in this directory or above.\n\
             SQL writes need a key: `clickhousectl cloud access request` (see \
             `cloud access --help`)."
        );
    }

    #[test]
    fn readonly_sql_error_hints_at_access_only_on_the_oauth_login() {
        let readonly = || clickhouse_cloud_api::Error::Sql {
            status: 500,
            code: "164".into(),
            details: "Cannot execute query in readonly mode".into(),
        };
        let bearer = CloudClient::for_tests_bearer("https://api.example.com/v1");
        let hinted = convert_query_error(&bearer, readonly(), test_query_target(None));
        let original = readonly().to_string();
        assert!(hinted.message.starts_with(&original), "{hinted}");
        assert!(hinted.message.contains("read-only OAuth login"), "{hinted}");
        assert!(
            hinted
                .message
                .contains("`clickhousectl cloud access request`"),
            "{hinted}"
        );
        assert_eq!(
            hinted.failure,
            Some(ApiFailure::with_status(FailureKind::SqlError, 500))
        );

        let key = CloudClient::new(
            Some("test-key"),
            Some("test-secret"),
            Some("https://api.example.com/v1"),
        )
        .unwrap();
        let plain = convert_query_error(&key, readonly(), test_query_target(None));
        assert_eq!(plain.message, original);
        let other = convert_query_error(
            &bearer,
            clickhouse_cloud_api::Error::Sql {
                status: 400,
                code: "62".into(),
                details: "Syntax error".into(),
            },
            test_query_target(None),
        );
        assert!(!other.message.contains("OAuth"), "{other}");
    }

    #[test]
    fn inline_query_only_conflicts_with_bytes_waiting_on_stdin() {
        assert!(!inline_query_conflicts_with_stdin(
            Some("SELECT 1"),
            StdinInput::Terminal
        ));
        assert!(!inline_query_conflicts_with_stdin(
            Some("SELECT 1"),
            StdinInput::Empty
        ));
        assert!(inline_query_conflicts_with_stdin(
            Some("SELECT 1"),
            StdinInput::Pending
        ));

        assert!(!inline_query_conflicts_with_stdin(
            None,
            StdinInput::Terminal
        ));
        assert!(!inline_query_conflicts_with_stdin(None, StdinInput::Empty));
        assert!(!inline_query_conflicts_with_stdin(
            None,
            StdinInput::Pending
        ));
    }

    #[cfg(unix)]
    fn test_pipe() -> (libc::c_int, libc::c_int) {
        let mut fds = [0 as libc::c_int; 2];
        // SAFETY: `fds` is a two-element array, which is what `pipe` writes.
        let created = unsafe { libc::pipe(fds.as_mut_ptr()) };
        assert_eq!(created, 0, "pipe() failed");
        (fds[0], fds[1])
    }

    #[cfg(unix)]
    fn write_byte(fd: libc::c_int) {
        // SAFETY: one byte is written from a live local buffer.
        let written = unsafe { libc::write(fd, b"x".as_ptr().cast(), 1) };
        assert_eq!(written, 1, "write() failed");
    }

    #[cfg(unix)]
    fn close_fd(fd: libc::c_int) {
        // SAFETY: each fd is closed exactly once by its owning test.
        unsafe { libc::close(fd) };
    }

    #[cfg(unix)]
    #[test]
    fn readiness_waits_for_a_producer_that_has_not_written_its_first_byte() {
        let (read_fd, write_fd) = test_pipe();
        assert!(
            !fd_becomes_readable(read_fd, 0),
            "nothing has been written yet"
        );

        let producer = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(100));
            write_byte(write_fd);
            close_fd(write_fd);
        });

        let started = std::time::Instant::now();
        assert!(fd_becomes_readable(
            read_fd,
            STDIN_FIRST_BYTE_TIMEOUT_MS as libc::c_int
        ));
        assert!(
            started.elapsed() < Duration::from_millis(u64::from(STDIN_FIRST_BYTE_TIMEOUT_MS) + 500),
            "the wait must stay bounded"
        );

        producer.join().unwrap();
        close_fd(read_fd);
    }

    #[cfg(unix)]
    #[test]
    fn readiness_gives_up_on_a_pipe_nobody_writes_to() {
        let (read_fd, write_fd) = test_pipe();

        let started = std::time::Instant::now();
        assert!(!fd_becomes_readable(
            read_fd,
            STDIN_FIRST_BYTE_TIMEOUT_MS as libc::c_int
        ));
        let waited = started.elapsed();
        assert!(
            waited < Duration::from_millis(u64::from(STDIN_FIRST_BYTE_TIMEOUT_MS) + 500),
            "waited {waited:?}"
        );

        close_fd(write_fd);
        close_fd(read_fd);
    }

    #[cfg(unix)]
    #[test]
    fn readiness_is_immediate_for_data_that_is_already_waiting() {
        let (read_fd, write_fd) = test_pipe();
        write_byte(write_fd);

        assert!(fd_becomes_readable(read_fd, 0));

        close_fd(write_fd);
        close_fd(read_fd);
    }

    #[cfg(windows)]
    #[test]
    fn windows_pipe_readiness_handles_buffered_delayed_idle_and_closed_pipes() {
        use std::io::Write as _;
        use std::os::windows::io::AsRawHandle as _;

        // Buffered data is immediately readable.
        let (reader, mut writer) = std::io::pipe().unwrap();
        writer.write_all(b"1").unwrap();
        assert!(handle_becomes_readable(reader.as_raw_handle(), 0));
        drop(writer);
        // Unread buffered data remains readable after the writer closes.
        assert!(handle_becomes_readable(reader.as_raw_handle(), 0));
        drop(reader);

        // Closed empty pipe returns false immediately (ERROR_BROKEN_PIPE).
        let (reader, writer) = std::io::pipe().unwrap();
        drop(writer);
        let started = std::time::Instant::now();
        assert!(!handle_becomes_readable(
            reader.as_raw_handle(),
            STDIN_FIRST_BYTE_TIMEOUT_MS
        ));
        assert!(started.elapsed() < Duration::from_millis(200));
        drop(reader);

        // Delayed producer wakes the poll before the timeout.
        let (reader, mut writer) = std::io::pipe().unwrap();
        assert!(!handle_becomes_readable(reader.as_raw_handle(), 0));
        let producer = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(100));
            let _ = writer.write_all(b"1");
        });
        assert!(handle_becomes_readable(
            reader.as_raw_handle(),
            STDIN_FIRST_BYTE_TIMEOUT_MS
        ));
        producer.join().unwrap();
        drop(reader);

        // Idle open pipe times out cleanly.
        let (reader, _writer) = std::io::pipe().unwrap();
        let started = std::time::Instant::now();
        assert!(!handle_becomes_readable(reader.as_raw_handle(), 60));
        assert!(started.elapsed() < Duration::from_millis(500));
    }
}
