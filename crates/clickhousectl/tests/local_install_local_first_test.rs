//! Subprocess coverage for offline local-first `local install` no-ops.

#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};

fn clickhousectl_binary() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_clickhousectl"))
}

fn install_with_existing_version(installed_version: &str, requested_spec: &str) -> Output {
    install_with_existing_version_to(installed_version, requested_spec, Stdio::piped())
}

fn install_with_existing_version_to(
    installed_version: &str,
    requested_spec: &str,
    stderr: Stdio,
) -> Output {
    let tempdir = tempfile::tempdir().expect("create tempdir");

    let version_dir = tempdir
        .path()
        .join(".clickhouse/versions")
        .join(installed_version);
    std::fs::create_dir_all(&version_dir).expect("create version dir");

    let binary = version_dir.join("clickhouse");
    std::fs::write(&binary, b"#!/bin/sh\necho stub\n").expect("write fake binary");
    let mut perms = std::fs::metadata(&binary).unwrap().permissions();
    perms.set_mode(0o755);
    std::fs::set_permissions(&binary, perms).unwrap();

    let output = Command::new(clickhousectl_binary())
        // Clear env so coding-agent detection does not switch output to JSON.
        .env_clear()
        .env("DO_NOT_TRACK", "1")
        .env("CHCTL_UPDATE_CHECK_TIMEOUT_MS", "0")
        .env("HOME", tempdir.path())
        .current_dir(tempdir.path())
        // Any remote resolve fails fast through this closed port.
        .env("HTTPS_PROXY", "http://127.0.0.1:9")
        .env("HTTP_PROXY", "http://127.0.0.1:9")
        .env("ALL_PROXY", "http://127.0.0.1:9")
        .args(["local", "install", requested_spec])
        .stderr(stderr)
        .output()
        .expect("run clickhousectl");
    assert!(
        !tempdir
            .path()
            .join(".clickhouse/last_update_check")
            .exists(),
        "a zero update-check timeout must skip the background request"
    );
    output
}

#[test]
fn local_install_minor_with_existing_match_does_not_hit_network() {
    let output = install_with_existing_version("25.12.9.61", "25.12");

    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success(),
        "expected success, got status {:?}\nstderr: {}",
        output.status,
        stderr
    );
    assert!(stderr.contains("25.12.9.61"), "{stderr}");
    assert!(stderr.contains("--force"), "{stderr}");
    assert!(
        output.stdout.is_empty(),
        "expected no generic install confirmation, got: {}",
        String::from_utf8_lossy(&output.stdout)
    );
}

#[test]
fn local_install_exact_with_existing_match_is_a_successful_no_op() {
    let version = "25.12.9.61";
    let output = install_with_existing_version(version, version);

    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success(),
        "expected success, got status {:?}\nstderr: {}",
        output.status,
        stderr
    );
    assert!(stderr.contains(version), "{stderr}");
    assert!(stderr.contains("--force"), "{stderr}");
    assert!(
        output.stdout.is_empty(),
        "expected no generic install confirmation, got: {}",
        String::from_utf8_lossy(&output.stdout)
    );
}

#[test]
fn local_install_no_op_survives_a_closed_stderr() {
    // Use a broken pipe (EPIPE) rather than a closed fd: Rust's Unix runtime maps closed stdio fds to /dev/null.
    let (reader, writer) = std::io::pipe().expect("create pipe");
    drop(reader);
    let version = "25.12.9.61";
    let output = install_with_existing_version_to(version, version, writer.into());
    assert_eq!(output.status.code(), Some(0), "{output:?}");
}
