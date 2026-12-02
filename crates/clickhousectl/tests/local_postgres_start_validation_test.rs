//! Subprocess coverage for local Postgres start preflight validation.

#![cfg(unix)]

use serde_json::{Value, json};
use std::io::{ErrorKind, Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::thread::{self, JoinHandle};
use std::time::Duration;

/// A free host port for a stored fixture instance. Resume refuses a stored
/// port another process holds (#1227), so each fixture reserves its own.
fn reserve_port() -> u16 {
    std::net::TcpListener::bind(("127.0.0.1", 0))
        .and_then(|listener| listener.local_addr())
        .expect("reserve stored Postgres port")
        .port()
}

fn clickhousectl_binary() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_clickhousectl"))
}

fn read_request(stream: &mut UnixStream) -> Option<String> {
    stream
        .set_nonblocking(false)
        .expect("make fake Docker connection blocking");
    stream
        .set_read_timeout(Some(Duration::from_secs(1)))
        .expect("set fake Docker read timeout");
    let mut request = Vec::new();
    let mut buffer = [0_u8; 1024];
    while !request.windows(4).any(|window| window == b"\r\n\r\n") {
        let bytes = match stream.read(&mut buffer) {
            Ok(bytes) => bytes,
            Err(error) if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {
                return None;
            }
            Err(error) => panic!("read fake Docker request: {error}"),
        };
        if bytes == 0 {
            return None;
        }
        request.extend_from_slice(&buffer[..bytes]);
    }
    Some(String::from_utf8(request).expect("Docker request is UTF-8"))
}

fn write_response(stream: &mut UnixStream, content_type: &str, body: &str) {
    let response = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    stream
        .write_all(response.as_bytes())
        .expect("write fake Docker response");
}

struct FakeDocker {
    requests: Arc<AtomicUsize>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl FakeDocker {
    /// `published_port` is the host port the started container publishes.
    fn start(socket_path: &Path, published_port: u16) -> Self {
        let listener = UnixListener::bind(socket_path).expect("bind fake Docker socket");
        listener
            .set_nonblocking(true)
            .expect("make fake Docker socket nonblocking");
        let requests = Arc::new(AtomicUsize::new(0));
        let stop = Arc::new(AtomicBool::new(false));
        let started = Arc::new(AtomicBool::new(false));
        let thread_requests = Arc::clone(&requests);
        let thread_stop = Arc::clone(&stop);
        let thread_started = Arc::clone(&started);
        let thread = thread::spawn(move || {
            while !thread_stop.load(Ordering::Relaxed) {
                let (mut stream, _) = match listener.accept() {
                    Ok(connection) => connection,
                    Err(error) if error.kind() == ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(5));
                        continue;
                    }
                    Err(error) => panic!("accept fake Docker request: {error}"),
                };
                let Some(request) = read_request(&mut stream) else {
                    continue;
                };
                thread_requests.fetch_add(1, Ordering::Relaxed);
                if request.contains("/_ping ") {
                    write_response(&mut stream, "text/plain", "OK");
                } else if request.contains("/containers/create") {
                    // macOS removes bind-mounted data through a short-lived container.
                    write_response(
                        &mut stream,
                        "application/json",
                        r#"{"Id":"cleanup-container","Warnings":[]}"#,
                    );
                } else if request.contains("/containers/cleanup-container/wait") {
                    write_response(&mut stream, "application/json", r#"{"StatusCode":0}"#);
                } else if request.contains("/containers/cleanup-container/start") {
                    write_response(&mut stream, "application/json", "");
                } else if request.contains("/containers/json") {
                    write_response(&mut stream, "application/json", "[]");
                } else if request.contains("/containers/existing-container/stop") {
                    thread_started.store(false, Ordering::Relaxed);
                    write_response(&mut stream, "application/json", "");
                } else if request.contains("/containers/existing-container/start") {
                    thread_started.store(true, Ordering::Relaxed);
                    write_response(&mut stream, "application/json", "");
                } else if request.contains("/containers/existing-container/exec") {
                    write_response(&mut stream, "application/json", r#"{"Id":"readiness"}"#);
                } else if request.contains("/exec/readiness/start") {
                    write_response(&mut stream, "application/json", "");
                } else if request.contains("/exec/readiness/json") {
                    write_response(
                        &mut stream,
                        "application/json",
                        r#"{"Running":false,"ExitCode":0}"#,
                    );
                } else if request.contains("/containers/decoy-container/json") {
                    write_response(
                        &mut stream,
                        "application/json",
                        r#"{"Id":"decoy-container","State":{"Running":false}}"#,
                    );
                } else if request.contains("/containers/existing-container/json") {
                    let body = json!({
                        "Id": "existing-container",
                        "Config": {
                            "Env": [
                                "POSTGRES_USER=stored-user",
                                "POSTGRES_PASSWORD=stored-password",
                                "POSTGRES_DB=stored-database"
                            ]
                        },
                        "State": {
                            "Running": thread_started.load(Ordering::Relaxed)
                        },
                        "NetworkSettings": {
                            "Ports": if thread_started.load(Ordering::Relaxed) {
                                json!({ "5432/tcp": [{
                                    "HostIp": "127.0.0.1",
                                    "HostPort": published_port.to_string()
                                }] })
                            } else {
                                json!({})
                            }
                        }
                    });
                    write_response(&mut stream, "application/json", &body.to_string());
                } else {
                    write_response(&mut stream, "application/json", "{}");
                }
            }
        });
        Self {
            requests,
            stop,
            thread: Some(thread),
        }
    }

    fn request_count(&self) -> usize {
        self.requests.load(Ordering::Relaxed)
    }
}

impl Drop for FakeDocker {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            thread.join().expect("join fake Docker daemon");
        }
    }
}

fn run_invalid_start(args: &[&str]) -> (Output, usize, bool) {
    let project = tempfile::tempdir().expect("create project tempdir");
    let home = tempfile::tempdir().expect("create home tempdir");
    let socket_path = home.path().join("docker.sock");
    let docker = FakeDocker::start(&socket_path, 0);
    let output = Command::new(clickhousectl_binary())
        .env_clear()
        .env("DO_NOT_TRACK", "1")
        .env("CHCTL_UPDATE_CHECK_TIMEOUT_MS", "0")
        .env("HOME", home.path())
        .env("DOCKER_HOST", format!("unix://{}", socket_path.display()))
        .current_dir(project.path())
        .args(["local", "--json", "postgres", "start"])
        .args(args)
        .output()
        .expect("run clickhousectl");
    let requests = docker.request_count();
    let project_state_created = project.path().join(".clickhouse").exists();
    (output, requests, project_state_created)
}

fn write_stopped_postgres_metadata(project: &Path, port: u16) {
    let servers = project.join(".clickhouse/servers");
    std::fs::create_dir_all(&servers).expect("create servers directory");
    std::fs::write(
        servers.join("default-pg18.json"),
        serde_json::to_vec_pretty(&json!({
            "name": "default-pg18",
            "pid": 0,
            "version": "postgres:18",
            "http_port": 0,
            "tcp_port": port,
            "started_at": "1700000000",
            "cwd": project.display().to_string(),
            "engine": "postgres",
            "container_id": "existing-container"
        }))
        .unwrap(),
    )
    .expect("write Postgres metadata");
}

fn run_resume(
    project: &Path,
    home: &Path,
    socket_path: &Path,
    json: bool,
    args: &[&str],
) -> Output {
    let mut command = Command::new(clickhousectl_binary());
    command
        .env_clear()
        .env("DO_NOT_TRACK", "1")
        .env("CHCTL_UPDATE_CHECK_TIMEOUT_MS", "0")
        .env("HOME", home)
        .env("DOCKER_HOST", format!("unix://{}", socket_path.display()))
        .current_dir(project)
        .arg("local");
    if json {
        command.arg("--json");
    }
    command
        .args(["postgres", "start"])
        .args(args)
        .output()
        .expect("run clickhousectl")
}

/// Clap's value parsers reject the other invalid inputs before dispatch
/// (unit-tested in `local/cli.rs`); the cross-flag env checks run in
/// `validate_post_parse` instead, so one of them proves that wiring.
#[test]
fn post_parse_env_conflicts_are_usage_errors_before_docker_or_project_state() {
    let (output, requests, project_state_created) = run_invalid_start(&[
        "--password",
        "from-flag",
        "--env",
        "POSTGRES_PASSWORD=from-env",
    ]);
    assert_eq!(
        output.status.code(),
        Some(2),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(requests, 0, "Docker was contacted");
    assert!(!project_state_created, "project state was created");
}

#[test]
fn bound_explicit_port_fails_locally_without_docker_or_project_state() {
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).expect("bind occupied port");
    let port = listener.local_addr().expect("occupied port address").port();
    let port_arg = port.to_string();

    let (output, requests, project_state_created) = run_invalid_start(&["--port", &port_arg]);

    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8(output.stderr).expect("stderr is UTF-8");
    let error: serde_json::Value = serde_json::from_str(&stderr).expect("structured port error");
    assert_eq!(error["error"]["code"], "port_in_use");
    let message = error["error"]["message"].as_str().expect("message");
    assert!(message.contains(&port.to_string()), "{message}");
    assert!(message.contains("--port"), "{message}");
    assert_eq!(
        error["error"]["command"],
        "clickhousectl local postgres start --help"
    );
    assert_eq!(requests, 0);
    assert!(!project_state_created);
}

#[test]
fn exhausted_auto_port_range_does_not_block_resume() {
    let project = tempfile::tempdir().expect("create project tempdir");
    let home = tempfile::tempdir().expect("create home tempdir");
    let stored_port = reserve_port();
    write_stopped_postgres_metadata(project.path(), stored_port);

    let socket_path = home.path().join("docker.sock");
    let docker = FakeDocker::start(&socket_path, stored_port);
    let _listeners: Vec<_> = (5432..=5532)
        .filter_map(
            |port| match std::net::TcpListener::bind(("127.0.0.1", port)) {
                Ok(listener) => Some(listener),
                Err(error) if error.kind() == ErrorKind::AddrInUse => None,
                Err(error) => panic!("bind Postgres port {port}: {error}"),
            },
        )
        .collect();

    let output = run_resume(project.path(), home.path(), &socket_path, true, &[]);

    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(docker.request_count() > 0, "resume did not contact Docker");
    let body: Value = serde_json::from_slice(&output.stdout).expect("parse start JSON");
    assert_eq!(body["port"], stored_port);
    assert_eq!(body["container_id"], "existing-container");
    assert_eq!(
        std::fs::read_to_string(project.path().join(".clickhouse/.gitignore")).unwrap(),
        "*\n"
    );
}

#[test]
fn password_env_override_reports_stored_settings_on_resume() {
    let project = tempfile::tempdir().expect("create project tempdir");
    let home = tempfile::tempdir().expect("create home tempdir");
    let stored_port = reserve_port();
    write_stopped_postgres_metadata(project.path(), stored_port);

    let socket_path = home.path().join("docker.sock");
    let _docker = FakeDocker::start(&socket_path, stored_port);
    let output = run_resume(
        project.path(),
        home.path(),
        &socket_path,
        false,
        &["--env", "POSTGRES_PASSWORD=ignored"],
    );

    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    // The resume note names the command that starts over instead.
    let stderr = String::from_utf8(output.stderr).expect("stderr is UTF-8");
    assert!(
        stderr.contains("`local postgres remove default`"),
        "{stderr}"
    );
}

#[test]
fn postgres_lifecycle_and_dotenv_name_forms_select_the_same_instance() {
    let check = |name: &str, selector: &[&str]| {
        let project = tempfile::tempdir().unwrap();
        let home = tempfile::tempdir().unwrap();
        let servers = project.path().join(".clickhouse/servers");
        let stored_port = reserve_port();
        write_stopped_postgres_metadata(project.path(), stored_port);
        let original = servers.join("default-pg18.json");
        let selected = servers.join(format!("{name}-pg18.json"));
        let mut metadata: Value =
            serde_json::from_slice(&std::fs::read(&original).unwrap()).unwrap();
        metadata["name"] = json!(format!("{name}-pg18"));
        std::fs::remove_file(original).unwrap();
        std::fs::write(&selected, metadata.to_string()).unwrap();
        let selected_data = servers.join(format!("{name}-pg18/data"));
        std::fs::create_dir_all(&selected_data).unwrap();
        let socket_path = home.path().join("docker.sock");
        let _docker = FakeDocker::start(&socket_path, stored_port);

        // Without --version, either name syntax resumes the sole stored major.
        let output = run_resume(project.path(), home.path(), &socket_path, true, selector);
        assert!(output.status.success(), "{selector:?}: {output:?}");
        let body: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(body["name"], name);
        assert_eq!(body["container_id"], "existing-container");
        assert_eq!(body["port"], stored_port);

        // A second major must remain untouched when --version disambiguates.
        let decoy = servers.join(format!("{name}-pg17.json"));
        metadata["name"] = json!(format!("{name}-pg17"));
        metadata["version"] = json!("postgres:17");
        metadata["container_id"] = json!("decoy-container");
        std::fs::write(&decoy, metadata.to_string()).unwrap();
        for action in ["dotenv", "stop", "remove"] {
            let output = Command::new(clickhousectl_binary())
                .env_clear()
                .env("DO_NOT_TRACK", "1")
                .env("CHCTL_UPDATE_CHECK_TIMEOUT_MS", "0")
                .env("HOME", home.path())
                .env("DOCKER_HOST", format!("unix://{}", socket_path.display()))
                .current_dir(project.path())
                .args(["local", "--json", "postgres", action])
                .args(selector)
                .args(["--version", "18"])
                .output()
                .unwrap();
            assert!(output.status.success(), "{action} {selector:?}: {output:?}");
            if action == "dotenv" {
                let contents = std::fs::read_to_string(project.path().join(".env")).unwrap();
                assert!(
                    contents
                        .lines()
                        .any(|line| line == format!("POSTGRES_PORT={stored_port}")),
                    "{contents}"
                );
            } else {
                let body: Value = serde_json::from_slice(&output.stdout).unwrap();
                assert_eq!(body["name"], name);
            }
            assert!(decoy.exists(), "{action} touched another major");
        }
        assert!(!selected.exists());
        assert!(!selected_data.exists());
    };
    // Each row has its own project, home and fake daemon, so they run at once.
    std::thread::scope(|scope| {
        for (name, selector) in [
            ("default", &[][..]),
            ("default", &["default"][..]),
            ("default", &["--name", "default"][..]),
            ("dev", &["dev"][..]),
            ("dev", &["--name", "dev"][..]),
        ] {
            scope.spawn(move || check(name, selector));
        }
    });
}
