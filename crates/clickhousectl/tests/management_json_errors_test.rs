//! Runtime failures for `update` and `skills` in JSON mode emit one error object on stderr.

use std::path::Path;
use std::process::Command;

fn isolated_command(home: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_clickhousectl"));
    command
        .env_clear()
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("DO_NOT_TRACK", "1");
    #[cfg(windows)]
    for var in ["SystemRoot", "TEMP", "TMP"] {
        if let Some(value) = std::env::var_os(var) {
            command.env(var, value);
        }
    }
    command
}

fn closed_proxy() -> String {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    drop(listener);
    format!("http://127.0.0.1:{port}")
}

#[test]
fn update_and_skills_network_failures_print_a_json_error_envelope() {
    let proxy = closed_proxy();
    let cases = [
        #[cfg(not(feature = "experimental"))]
        (vec!["update", "--check", "--json"], "transport", false),
        // Never plain `update`: if the proxy were ignored it would replace
        // the test binary.
        #[cfg(not(feature = "experimental"))]
        (vec!["update", "--check"], "transport", true),
        (
            vec!["skills", "--agent", "claude", "--json"],
            "transport",
            false,
        ),
    ];
    for (args, code, agent) in cases {
        let dir = tempfile::tempdir().unwrap();
        let mut command = isolated_command(dir.path());
        command
            .env("CHCTL_UPDATE_CHECK_TIMEOUT_MS", "0")
            .env("HTTPS_PROXY", &proxy)
            .env("HTTP_PROXY", &proxy)
            .current_dir(dir.path())
            .args(&args);
        if agent {
            command.env("AI_AGENT", "1");
        }
        let output = command.output().unwrap();
        assert_eq!(output.status.code(), Some(1), "{args:?}: {output:?}");
        assert!(output.stdout.is_empty(), "{args:?}: {output:?}");
        let envelope: serde_json::Value = serde_json::from_slice(&output.stderr)
            .unwrap_or_else(|error| panic!("{args:?}: stderr is not one JSON object: {error}"));
        assert_eq!(envelope["error"]["code"], code, "{args:?}");
        assert!(envelope["error"]["message"].is_string(), "{args:?}");
        assert!(!dir.path().join(".agents").exists());
    }
}

/// Closed proxy ensures a missed npm refusal fails as `transport` instead of replacing the test binary.
#[cfg(not(feature = "experimental"))]
#[test]
fn update_refuses_an_npm_install_without_a_request() {
    let proxy = closed_proxy();
    let dir = tempfile::tempdir().unwrap();
    let output = isolated_command(dir.path())
        .env("CHCTL_UPDATE_CHECK_TIMEOUT_MS", "0")
        .env("HTTPS_PROXY", &proxy)
        .env("HTTP_PROXY", &proxy)
        .env("CLICKHOUSECTL_INSTALL_CHANNEL", "npm")
        .current_dir(dir.path())
        .args(["update", "--json"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert!(output.stdout.is_empty(), "{output:?}");
    let envelope: serde_json::Value = serde_json::from_slice(&output.stderr).unwrap();
    assert_eq!(envelope["error"]["code"], "package_managed");
    assert_eq!(
        envelope["error"]["command"],
        "npm install -g clickhousectl@latest"
    );
}

#[test]
fn a_stalled_skills_download_times_out() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let proxy = format!("http://{}", listener.local_addr().unwrap());
    // Accepted connections are held open, unanswered, until the test ends.
    std::thread::spawn(move || {
        let held: Vec<_> = listener.incoming().collect();
        drop(held);
    });
    let dir = tempfile::tempdir().unwrap();
    let output = isolated_command(dir.path())
        .env("CHCTL_UPDATE_CHECK_TIMEOUT_MS", "0")
        .env("CHCTL_SKILLS_DOWNLOAD_TIMEOUT_MS", "200")
        .env("HTTPS_PROXY", &proxy)
        .env("HTTP_PROXY", &proxy)
        .current_dir(dir.path())
        .args(["skills", "--agent", "claude", "--json"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert!(output.stdout.is_empty(), "{output:?}");
    let envelope: serde_json::Value = serde_json::from_slice(&output.stderr).unwrap();
    assert_eq!(envelope["error"]["code"], "timeout");
    assert!(!dir.path().join(".agents").exists());
}

#[cfg(feature = "experimental")]
#[test]
fn experimental_update_is_inert_without_network_access() {
    let proxy = closed_proxy();
    for args in [
        vec!["update", "--check", "--json"],
        vec!["update", "--json"],
    ] {
        let dir = tempfile::tempdir().unwrap();
        let output = isolated_command(dir.path())
            .env("HTTPS_PROXY", &proxy)
            .env("HTTP_PROXY", &proxy)
            .current_dir(dir.path())
            .args(&args)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(0), "{args:?}: {output:?}");
        assert!(output.stderr.is_empty(), "{args:?}: {output:?}");
        let body: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(body["action"], "up_to_date", "{args:?}");
        assert_eq!(body["current_version"], body["latest_version"], "{args:?}");
        assert!(
            body["current_version"]
                .as_str()
                .unwrap()
                .contains("experimental"),
            "{args:?}: {body}"
        );
        assert!(!dir.path().join(".clickhouse/last_update_check").exists());
    }
}

#[cfg(not(unix))]
#[test]
fn windows_hides_local_from_help_and_rejects_local_commands() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    std::fs::create_dir_all(&home).unwrap();

    let run = |args: &[&str], extra_env: &[(&str, &str)]| {
        let mut command = isolated_command(&home);
        command
            .env("CHCTL_UPDATE_CHECK_TIMEOUT_MS", "0")
            .current_dir(dir.path())
            .args(args)
            .stdin(std::process::Stdio::null());
        for (key, value) in extra_env {
            command.env(key, value);
        }
        command.output().expect("failed to spawn clickhousectl")
    };

    // `--help` must not list the `local` subcommand on Windows.
    let help = run(&["--help"], &[]);
    assert!(help.status.success(), "{help:?}");
    let help_stdout = String::from_utf8_lossy(&help.stdout);
    assert!(
        !help_stdout
            .lines()
            .any(|line| line.trim_start().starts_with("local")),
        "top-level --help must not list `local` on Windows:\n{help_stdout}"
    );

    // `local` commands (including `--help` and `-- --json`) exit 1 with human stderr.
    for (args, env) in [
        (&["local", "status"][..], &[][..]),
        (
            &["local", "clickhouse", "start", "--version", "25.12"][..],
            &[][..],
        ),
        (&["local", "--help"][..], &[][..]),
        (&["local", "--", "--json"][..], &[][..]),
        (&["local", "status", "--", "--json"][..], &[][..]),
        (
            &["local", "status"][..],
            &[("AI_AGENT", "1"), ("CLICKHOUSECTL_AUTO_JSON", "0")][..],
        ),
    ] {
        let output = run(args, env);
        assert_eq!(output.status.code(), Some(1), "{args:?}: {output:?}");
        assert!(output.stdout.is_empty(), "{args:?}: {output:?}");
        assert!(!output.stderr.is_empty(), "{args:?}: {output:?}");
        assert!(
            serde_json::from_slice::<serde_json::Value>(&output.stderr).is_err(),
            "{args:?}: expected human stderr, got JSON: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    // Explicit `--json` before `--` or agent auto-JSON emits one `unsupported_platform` JSON object.
    for (args, env) in [
        (&["local", "status", "--json"][..], &[][..]),
        (&["local", "--json", "status"][..], &[][..]),
        (&["local", "status"][..], &[("AI_AGENT", "1")][..]),
    ] {
        let output = run(args, env);
        assert_eq!(output.status.code(), Some(1), "{args:?}: {output:?}");
        assert!(output.stdout.is_empty(), "{args:?}: {output:?}");
        let envelope: serde_json::Value =
            serde_json::from_slice(&output.stderr).unwrap_or_else(|error| {
                panic!(
                    "{args:?}: stderr is not one JSON object ({error}): {}",
                    String::from_utf8_lossy(&output.stderr)
                )
            });
        assert_eq!(
            envelope["error"]["code"], "unsupported_platform",
            "{args:?}"
        );
        assert!(
            !envelope["error"]["message"]
                .as_str()
                .unwrap_or_default()
                .is_empty(),
            "{args:?}: {envelope}"
        );
    }
}
