//! Subprocess coverage for ClickHouse watchdog/server PID reporting and stop escalation.
//! Uses `support/fake_clickhouse.rs` to fork a real watchdog/server pair for native process discovery;
//! global listings are filtered by project to isolate parallel test fixtures.

#![cfg(unix)]

#[path = "support/fake_clickhouse.rs"]
mod fake_clickhouse;

use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::{Duration, Instant};

const VERSION: &str = "26.9.1.531";
const HTTP_PORT_BASE: u16 = 18900;
const TCP_PORT_BASE: u16 = 19900;
const WAIT_TIMEOUT: Duration = Duration::from_secs(5);

/// Unique ports per fixture so parallel tests remain distinguishable in process discovery.
fn ports_for(label: &str) -> (u16, u16) {
    let mut hash: u32 = 2166136261;
    for byte in label.bytes() {
        hash ^= u32::from(byte);
        hash = hash.wrapping_mul(16777619);
    }
    let offset = (hash % 50) as u16;
    (HTTP_PORT_BASE + offset, TCP_PORT_BASE + offset)
}

fn clickhousectl_binary() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_clickhousectl"))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Supervision {
    /// Forwards SIGTERM to the supervised server and exits with it.
    Watchdog,
    /// Ignores SIGTERM so `stop` must escalate to SIGKILL.
    WatchdogIgnoringSigterm,
    /// No watchdog (like `CLICKHOUSE_WATCHDOG_ENABLE=0`): spawned process is the server.
    None,
}

impl Supervision {
    fn forks_a_child(self) -> bool {
        self != Supervision::None
    }

    fn ignores_sigterm(self) -> bool {
        self == Supervision::WatchdogIgnoringSigterm
    }
}

struct Fixture {
    // Drop the process guard before removing directories used as process CWDs.
    _processes: fake_clickhouse::ProcessGuard,
    _root: tempfile::TempDir,
    home: PathBuf,
    project: PathBuf,
    pid_file: PathBuf,
    path: String,
    supervision: Supervision,
    http_port: u16,
    tcp_port: u16,
}

impl Fixture {
    fn new(label: &str, supervision: Supervision) -> Self {
        let (http_port, tcp_port) = ports_for(label);
        let root = tempfile::Builder::new()
            .prefix(&format!("clickhousectl-watchdog-pid-{label}-"))
            .tempdir()
            .expect("create isolated test root");
        let home = root.path().join("home");
        let project = root.path().join("project");
        let pid_file = root.path().join("fake-clickhouse-pids");
        let binary = home.join(format!(".clickhouse/versions/{VERSION}/clickhouse"));

        std::fs::create_dir_all(&home).expect("create isolated HOME");
        std::fs::create_dir_all(&project).expect("create project directory");
        fake_clickhouse::install(&binary);
        std::fs::write(home.join(".clickhouse/default"), VERSION)
            .expect("select the fake version as latest");

        // Exclude Homebrew/local bin paths so host `docker` is unreachable during recovery.
        let path = "/usr/bin:/bin:/usr/sbin:/sbin".to_string();

        Self {
            _processes: fake_clickhouse::ProcessGuard {
                pid_file: pid_file.clone(),
            },
            _root: root,
            home,
            project,
            pid_file,
            path,
            supervision,
            http_port,
            tcp_port,
        }
    }

    fn run(&self, args: &[&str]) -> Output {
        let mut command = Command::new(clickhousectl_binary());
        command
            // Clear env so coding-agent detection does not switch output to JSON.
            .env_clear()
            .env("DO_NOT_TRACK", "1")
            .env("CHCTL_UPDATE_CHECK_TIMEOUT_MS", "0")
            .env("HOME", &self.home)
            .env("PATH", &self.path)
            .env("FAKE_CLICKHOUSE_PID_FILE", &self.pid_file)
            .env(
                "FAKE_CLICKHOUSE_WATCHDOG",
                if self.supervision.forks_a_child() {
                    "1"
                } else {
                    "0"
                },
            )
            .env(
                "FAKE_CLICKHOUSE_IGNORE_SIGTERM",
                if self.supervision.ignores_sigterm() {
                    "1"
                } else {
                    "0"
                },
            )
            .current_dir(&self.project)
            .args(args);
        if self.supervision.ignores_sigterm() {
            // Shorten grace period since SIGTERM is ignored and `stop` always escalates.
            command.env("CHCTL_TERM_TIMEOUT_MS", "200");
        }
        command.output().expect("run shipped clickhousectl binary")
    }

    fn start(&self, name: &str) -> u32 {
        let output = self.run(&[
            "local",
            "--json",
            "server",
            "start",
            name,
            "--http-port",
            &self.http_port.to_string(),
            "--tcp-port",
            &self.tcp_port.to_string(),
            "--no-wait",
        ]);
        assert_eq!(
            output.status.code(),
            Some(0),
            "start stderr: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let body: Value = serde_json::from_slice(&output.stdout).expect("parse start JSON");
        let pid = body["pid"].as_u64().expect("start PID") as u32;
        // Wait until the watchdog has installed its handler and recorded its server child.
        let expected_records = if self.supervision.forks_a_child() {
            2
        } else {
            1
        };
        wait_for_records(&self.pid_file, expected_records);
        pid
    }

    fn recorded_pid(&self, role: &str) -> u32 {
        let records = fake_clickhouse::records(&self.pid_file);
        records
            .iter()
            .find(|record| record.role == role)
            .map(|record| record.pid)
            .unwrap_or_else(|| panic!("no {role} record in {records:?}"))
    }

    fn listed_pid(&self, args: &[&str]) -> u32 {
        let output = self.run(args);
        assert_eq!(
            output.status.code(),
            Some(0),
            "list stderr: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let body: Value = serde_json::from_slice(&output.stdout).expect("parse list JSON");
        let project = self
            .project
            .canonicalize()
            .expect("canonicalize project")
            .display()
            .to_string();
        let servers: Vec<&Value> = body["servers"]
            .as_array()
            .expect("servers array")
            .iter()
            .filter(|server| {
                server
                    .get("project")
                    .is_none_or(|listed| *listed == project)
            })
            .collect();
        assert_eq!(servers.len(), 1, "unexpected server list: {body}");
        servers[0]["pid"].as_u64().expect("listed PID") as u32
    }

    fn metadata_path(&self, name: &str) -> PathBuf {
        self.project
            .join(".clickhouse/servers")
            .join(format!("{name}.json"))
    }
}

fn wait_for_records(pid_file: &Path, expected: usize) {
    let deadline = Instant::now() + WAIT_TIMEOUT;
    while Instant::now() < deadline {
        if fake_clickhouse::records(pid_file).len() >= expected {
            return;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    panic!("fake ClickHouse never recorded {expected} process(es)");
}

fn is_alive(pid: u32) -> bool {
    unsafe { libc::kill(pid as i32, 0) == 0 }
}

/// Polls for `pid` to exit (needed when the fake watchdog forwards SIGTERM and exits
/// before the child dies; SIGKILL escalation verifies both processes synchronously).
fn wait_for_exit(pid: u32) -> bool {
    let deadline = Instant::now() + WAIT_TIMEOUT;
    while Instant::now() < deadline {
        if !is_alive(pid) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    !is_alive(pid)
}

const PROJECT_LIST: &[&str] = &["local", "--json", "server", "list"];
const GLOBAL_LIST: &[&str] = &["local", "--json", "server", "list", "--global"];

#[test]
fn both_list_views_report_the_watchdog_pid() {
    let fixture = Fixture::new("agree", Supervision::Watchdog);
    let started = fixture.start("pidcheck");

    let watchdog = fixture.recorded_pid("watchdog");
    let server = fixture.recorded_pid("server");
    assert_ne!(watchdog, server, "the fixture must fork a real child");
    assert_eq!(started, watchdog, "start records the supervising process");

    let project_pid = fixture.listed_pid(PROJECT_LIST);
    let global_pid = fixture.listed_pid(GLOBAL_LIST);

    assert_eq!(
        project_pid, global_pid,
        "the project-scoped and --global views must agree on the PID"
    );
    assert_eq!(global_pid, watchdog);
    assert_ne!(
        global_pid, server,
        "reporting the supervised child hands users a PID whose watchdog \
         outlives it"
    );
}

#[test]
fn orphan_recovery_records_the_watchdog_pid() {
    let fixture = Fixture::new("recovery", Supervision::Watchdog);
    fixture.start("pidcheck");
    let watchdog = fixture.recorded_pid("watchdog");

    std::fs::remove_file(fixture.metadata_path("pidcheck")).expect("remove server metadata");

    let project_pid = fixture.listed_pid(PROJECT_LIST);

    assert_eq!(
        project_pid, watchdog,
        "recovered metadata must carry the PID that stops the server"
    );
    assert_eq!(project_pid, fixture.listed_pid(GLOBAL_LIST));
}

#[test]
fn a_server_without_a_watchdog_reports_its_own_pid() {
    let fixture = Fixture::new("no-watchdog", Supervision::None);
    let started = fixture.start("pidcheck");
    let server = fixture.recorded_pid("server");

    assert_eq!(started, server);
    assert_eq!(fixture.listed_pid(PROJECT_LIST), server);
    assert_eq!(fixture.listed_pid(GLOBAL_LIST), server);
}

#[test]
fn each_fixture_label_gets_its_own_port_pair() {
    let labels = ["agree", "recovery", "no-watchdog", "stop", "escalate"];
    let mut pairs: Vec<_> = labels.iter().map(|label| ports_for(label)).collect();
    pairs.sort_unstable();
    pairs.dedup();

    assert_eq!(
        pairs.len(),
        labels.len(),
        "two of these tests would claim the same ports: {pairs:?}"
    );
}

#[test]
fn stop_terminates_the_watchdog_and_the_server_it_supervises() {
    let fixture = Fixture::new("stop", Supervision::Watchdog);
    fixture.start("pidcheck");
    let watchdog = fixture.recorded_pid("watchdog");
    let server = fixture.recorded_pid("server");

    let output = fixture.run(&["local", "--json", "server", "stop", "pidcheck"]);
    assert_eq!(
        output.status.code(),
        Some(0),
        "stop stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let body: Value = serde_json::from_slice(&output.stdout).expect("parse stop JSON");
    assert_eq!(body["already_stopped"], Value::Bool(false), "{body}");

    assert!(wait_for_exit(watchdog), "the signalled watchdog must exit");
    assert!(
        wait_for_exit(server),
        "the watchdog forwards the SIGTERM, so the server goes with it"
    );
}

#[test]
fn stop_escalating_to_sigkill_takes_the_supervised_server_with_it() {
    let fixture = Fixture::new("escalate", Supervision::WatchdogIgnoringSigterm);
    fixture.start("pidcheck");
    let watchdog = fixture.recorded_pid("watchdog");
    let server = fixture.recorded_pid("server");

    let output = fixture.run(&["local", "--json", "server", "stop", "pidcheck"]);
    assert_eq!(
        output.status.code(),
        Some(0),
        "stop stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let body: Value = serde_json::from_slice(&output.stdout).expect("parse stop JSON");
    assert_eq!(body["already_stopped"], Value::Bool(false), "{body}");

    // Success is only reported once the CLI has verified both processes, so
    // these need no polling.
    assert!(!is_alive(watchdog), "the watchdog must be SIGKILLed");
    assert!(
        !is_alive(server),
        "a SIGKILLed watchdog cannot forward the signal, so the server it \
         supervised has to be killed with it"
    );
}
