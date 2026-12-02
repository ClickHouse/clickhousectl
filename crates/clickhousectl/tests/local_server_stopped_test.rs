//! Regression coverage for stopped ClickHouse server metadata (issue #324),
//! and for restarting a stopped server on the version it last ran (#1230).

#![cfg(unix)]

use serde_json::{Value, json};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn clickhousectl_binary() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_clickhousectl"))
}

fn write_server_metadata(project: &Path, pid: u32) -> PathBuf {
    let servers = project.join(".clickhouse/servers");
    std::fs::create_dir_all(servers.join("default/data")).expect("create server data dir");
    let metadata = servers.join("default.json");
    std::fs::write(
        &metadata,
        serde_json::to_vec_pretty(&json!({
            "name": "default",
            "pid": pid,
            "version": "25.12.9.61",
            "http_port": 8123,
            "tcp_port": 9000,
            "started_at": "1700000000",
            "cwd": project.display().to_string(),
            "engine": "clickhouse"
        }))
        .unwrap(),
    )
    .expect("write server metadata");
    metadata
}

fn run(project: &Path, home: &Path, args: &[&str]) -> Output {
    Command::new(clickhousectl_binary())
        .env_clear()
        .env("DO_NOT_TRACK", "1")
        .env("CHCTL_UPDATE_CHECK_TIMEOUT_MS", "0")
        .env("HOME", home)
        .env("PATH", "/usr/bin:/bin")
        .current_dir(project)
        .args(args)
        .output()
        .expect("run clickhousectl")
}

fn install_fake_clickhouse(home: &Path) {
    install_fake_clickhouse_version(home, "25.12.9.61");
}

fn install_fake_clickhouse_version(home: &Path, version: &str) {
    let binary = home.join(format!(".clickhouse/versions/{version}/clickhouse"));
    std::fs::create_dir_all(binary.parent().unwrap()).expect("create fake version dir");
    std::fs::write(
        &binary,
        b"#!/bin/sh\ntrap 'exit 0' TERM INT\nwhile :; do sleep 1; done\n",
    )
    .expect("write fake ClickHouse");
    let mut permissions = std::fs::metadata(&binary).unwrap().permissions();
    permissions.set_mode(0o755);
    std::fs::set_permissions(binary, permissions).expect("make fake ClickHouse executable");
}

fn assert_stopped_list(output: &Output, version: Option<&str>) {
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let body: Value = serde_json::from_slice(&output.stdout).expect("parse list JSON");
    assert_eq!(body["total_servers"], 1);
    assert_eq!(body["total_running_servers"], 0);
    let server = &body["servers"][0];
    assert_eq!(server["name"], "default");
    assert_eq!(server["running"], false);
    assert!(server.get("pid").is_none());
    assert_eq!(server.get("version").and_then(Value::as_str), version);
    assert!(server.get("http_port").is_none());
    assert!(server.get("tcp_port").is_none());
}

struct ProcessGuard {
    pid: u32,
    active: bool,
}

impl ProcessGuard {
    fn new(pid: u32) -> Self {
        Self { pid, active: true }
    }

    fn disarm(&mut self) {
        self.active = false;
    }
}

impl Drop for ProcessGuard {
    fn drop(&mut self) {
        if self.active {
            unsafe {
                libc::kill(self.pid as i32, libc::SIGKILL);
            }
        }
    }
}

#[test]
fn stopping_clickhouse_retains_metadata_and_lists_it_as_stopped() {
    let project = tempfile::tempdir().expect("create project tempdir");
    let home = tempfile::tempdir().expect("create home tempdir");
    install_fake_clickhouse(home.path());

    let start = run(
        project.path(),
        home.path(),
        &[
            "local",
            "--json",
            "server",
            "start",
            "--version",
            "25.12.9.61",
            "--no-wait",
        ],
    );
    assert!(
        start.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&start.stderr)
    );
    let start_body: Value = serde_json::from_slice(&start.stdout).expect("parse start JSON");
    let pid = start_body["pid"].as_u64().expect("start PID") as u32;
    let mut process = ProcessGuard::new(pid);
    let metadata = project.path().join(".clickhouse/servers/default.json");

    let stop = run(
        project.path(),
        home.path(),
        &["local", "--json", "server", "stop"],
    );
    assert!(
        stop.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&stop.stderr)
    );
    process.disarm();
    let body: Value = serde_json::from_slice(&stop.stdout).expect("parse stop JSON");
    assert_eq!(body["name"], "default");
    assert_eq!(body["already_stopped"], false);
    assert_eq!(body["selection"], "implicit");

    let mut saved: Value = serde_json::from_slice(&std::fs::read(&metadata).unwrap()).unwrap();
    assert_eq!(saved["pid"], 0);
    assert_eq!(saved["version"], "");
    assert_eq!(saved["http_port"], 0);
    assert_eq!(saved["tcp_port"], 0);
    // The fake never answered readiness probes, so its version is not the
    // one the data dir last ran (#1230).
    assert!(saved.get("last_version").is_none());
    assert_stopped_list(
        &run(
            project.path(),
            home.path(),
            &["local", "--json", "server", "list"],
        ),
        None,
    );

    // A bare restart of a server last seen ready on 25.12.9.61 keeps its data
    // dir on that version, not the default (#1230).
    saved["last_version"] = json!("25.12.9.61");
    std::fs::write(&metadata, serde_json::to_vec_pretty(&saved).unwrap()).unwrap();
    install_fake_clickhouse_version(home.path(), "26.9.1.1312");
    std::fs::write(home.path().join(".clickhouse/default"), "26.9.1.1312\n").unwrap();
    let restart = run(
        project.path(),
        home.path(),
        &["local", "--json", "server", "start", "--no-wait"],
    );
    assert!(
        restart.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&restart.stderr)
    );
    let restart_body: Value = serde_json::from_slice(&restart.stdout).expect("parse start JSON");
    let mut process = ProcessGuard::new(restart_body["pid"].as_u64().expect("start PID") as u32);
    assert_eq!(restart_body["version"], "25.12.9.61");
    let stop = run(
        project.path(),
        home.path(),
        &["local", "--json", "server", "stop"],
    );
    assert!(stop.status.success());
    process.disarm();

    // Once that version is removed, a bare restart refuses rather than
    // switching the data dir to the default.
    std::fs::remove_dir_all(home.path().join(".clickhouse/versions/25.12.9.61")).unwrap();
    let restart = run(
        project.path(),
        home.path(),
        &["local", "--json", "server", "start", "--no-wait"],
    );
    assert_eq!(json_error_code(&restart), "version_not_installed");
    let error: Value = serde_json::from_slice(&restart.stderr).unwrap();
    assert_eq!(
        error["error"]["command"],
        "clickhousectl local install 25.12.9.61"
    );
}

#[test]
fn running_server_remove_has_stop_first_error_and_start_keeps_collision_error() {
    let project = tempfile::tempdir().expect("create project tempdir");
    let home = tempfile::tempdir().expect("create home tempdir");
    install_fake_clickhouse(home.path());

    let start = run(
        project.path(),
        home.path(),
        &[
            "local",
            "--json",
            "server",
            "start",
            "--name",
            "test2",
            "--version",
            "25.12.9.61",
            "--no-wait",
        ],
    );
    assert!(
        start.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&start.stderr)
    );
    let start_body: Value = serde_json::from_slice(&start.stdout).expect("parse start JSON");
    let pid = start_body["pid"].as_u64().expect("start PID") as u32;
    let mut process = ProcessGuard::new(pid);

    let remove = run(
        project.path(),
        home.path(),
        &["local", "server", "remove", "test2"],
    );
    assert_eq!(remove.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&remove.stderr);
    assert!(stderr.contains("'test2'"), "{stderr}");
    assert!(
        stderr.contains("`clickhousectl local clickhouse stop test2`"),
        "{stderr}"
    );

    let restart = run(
        project.path(),
        home.path(),
        &["local", "server", "start", "--name", "test2"],
    );
    assert_eq!(restart.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&restart.stderr).contains("'test2'"));
    let restart = run(
        project.path(),
        home.path(),
        &["local", "--json", "server", "start", "--name", "test2"],
    );
    assert_eq!(json_error_code(&restart), "server_running");

    let stop = run(
        project.path(),
        home.path(),
        &["local", "server", "stop", "test2"],
    );
    assert!(
        stop.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&stop.stderr)
    );
    process.disarm();
}

#[test]
fn stale_clickhouse_metadata_is_retained_as_stopped() {
    let project = tempfile::tempdir().expect("create project tempdir");
    let home = tempfile::tempdir().expect("create home tempdir");
    let metadata = write_server_metadata(project.path(), u32::MAX);

    let first = run(
        project.path(),
        home.path(),
        &["local", "--json", "server", "list"],
    );
    // Metadata without `last_version` was never seen ready by this CLI, so a
    // dead server records no version.
    assert_stopped_list(&first, None);

    let saved: Value = serde_json::from_slice(&std::fs::read(&metadata).unwrap()).unwrap();
    assert_eq!(saved["pid"], 0);
    assert_eq!(saved["version"], "");
    assert!(saved.get("last_version").is_none());
    assert_eq!(saved["http_port"], 0);
    assert_eq!(saved["tcp_port"], 0);

    let second = run(
        project.path(),
        home.path(),
        &["local", "--json", "server", "list"],
    );
    assert_stopped_list(&second, None);
    assert!(metadata.exists());
}

#[test]
fn stopped_server_connection_commands_fail_without_using_saved_ports() {
    let project = tempfile::tempdir().expect("create project tempdir");
    let home = tempfile::tempdir().expect("create home tempdir");
    write_server_metadata(project.path(), 0);

    let client = run(
        project.path(),
        home.path(),
        &["local", "client", "--name", "default"],
    );
    assert_eq!(client.status.code(), Some(1));
    let client_stderr = String::from_utf8_lossy(&client.stderr);
    assert!(client_stderr.contains("'default'"), "{client_stderr}");
    assert!(client_stderr.contains(&project.path().canonicalize().unwrap().display().to_string()));
    assert!(client_stderr.contains("`clickhousectl local clickhouse list`"));
    assert!(client_stderr.contains("`clickhousectl local clickhouse start <name>`"));
    assert!(!client_stderr.contains("8123"));
    assert!(!client_stderr.contains("9000"));
    let client = run(
        project.path(),
        home.path(),
        &["local", "--json", "client", "--name", "default"],
    );
    assert_eq!(
        json_error_code(&client),
        "managed_client_server_not_running"
    );

    let dotenv = run(
        project.path(),
        home.path(),
        &["local", "server", "dotenv", "--name", "default"],
    );
    assert_eq!(dotenv.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&dotenv.stderr).contains("'default'"));
    let dotenv = run(
        project.path(),
        home.path(),
        &["local", "--json", "server", "dotenv", "--name", "default"],
    );
    assert_eq!(json_error_code(&dotenv), "server_not_running");
    assert!(!project.path().join(".env").exists());
}

fn json_error_code(output: &Output) -> String {
    assert_eq!(output.status.code(), Some(1));
    let error: Value = serde_json::from_slice(&output.stderr).expect("parse JSON error");
    error["error"]["code"]
        .as_str()
        .expect("error code")
        .to_owned()
}
