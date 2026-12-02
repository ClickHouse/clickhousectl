//! Subprocess coverage for `local udf init` and the `udfs/` entry of the
//! `local init` scaffold.

#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn clickhousectl_binary() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_clickhousectl"))
}

fn run(project: &Path, home: &Path, args: &[&str]) -> Output {
    Command::new(clickhousectl_binary())
        .env_clear()
        .env("DO_NOT_TRACK", "1")
        .env("CHCTL_UPDATE_CHECK_TIMEOUT_MS", "0")
        .env("HOME", home)
        .current_dir(project)
        .args(args)
        .output()
        .expect("run clickhousectl")
}

fn stdout_json(output: &Output) -> serde_json::Value {
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).expect("stdout is a single JSON object")
}

fn is_executable(path: &Path) -> bool {
    std::fs::metadata(path).unwrap().permissions().mode() & 0o111 == 0o111
}

#[test]
fn udf_init_scaffolds_a_python_definition_and_entrypoint() {
    let project = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();

    let output = run(
        project.path(),
        home.path(),
        &["local", "udf", "init", "my_fn", "--json"],
    );
    let json = stdout_json(&output);
    assert_eq!(
        json,
        serde_json::json!({
            "name": "my_fn",
            "dir": "clickhouse/udfs/my_fn",
            "created": ["udf.json", "main.py"],
            "warnings": []
        })
    );

    let dir = project.path().join("clickhouse/udfs/my_fn");
    let definition: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(dir.join("udf.json")).unwrap()).unwrap();
    assert_eq!(definition["functionName"], "my_fn");
    assert_eq!(definition["type"], "executable");
    assert_eq!(definition["runtime"], "python3.11");
    assert_eq!(definition["returnType"], "String");
    assert_eq!(definition["arguments"][0]["type"], "String");
    assert!(definition.get("uploadId").is_none());

    let entrypoint = std::fs::read_to_string(dir.join("main.py")).unwrap();
    assert!(entrypoint.starts_with("#!/usr/bin/env python3\n"));
    assert!(is_executable(&dir.join("main.py")));
    assert!(!is_executable(&dir.join("udf.json")));
}

#[test]
fn udf_init_is_idempotent_and_keeps_edited_files() {
    let project = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    let args = ["local", "udf", "init", "my_fn", "--json"];

    stdout_json(&run(project.path(), home.path(), &args));
    let entrypoint = project.path().join("clickhouse/udfs/my_fn/main.py");
    std::fs::write(&entrypoint, "print('edited')\n").unwrap();
    std::fs::remove_file(project.path().join("clickhouse/udfs/my_fn/udf.json")).unwrap();

    let json = stdout_json(&run(project.path(), home.path(), &args));
    assert_eq!(json["created"], serde_json::json!(["udf.json"]));
    assert_eq!(
        std::fs::read_to_string(&entrypoint).unwrap(),
        "print('edited')\n"
    );

    let human = run(
        project.path(),
        home.path(),
        &["local", "udf", "init", "my_fn"],
    );
    assert!(human.status.success());
    let stdout = String::from_utf8_lossy(&human.stdout);
    assert_eq!(stdout.lines().count(), 1, "{stdout}");
    assert!(stdout.ends_with(" clickhouse/udfs/my_fn\n"), "{stdout}");
}

#[test]
fn udf_init_native_pool_scaffolds_architecture_dirs() {
    let project = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();

    let output = run(
        project.path(),
        home.path(),
        &[
            "local",
            "udf",
            "init",
            "native_fn",
            "--runtime",
            "native",
            "--type",
            "executable_pool",
            "--json",
        ],
    );
    let json = stdout_json(&output);
    assert_eq!(json["dir"], "clickhouse/udfs/native_fn");
    assert_eq!(
        json["created"],
        serde_json::json!(["udf.json", "amd64/", "arm64/"])
    );
    assert!(
        json["next_step"]
            .as_str()
            .is_some_and(|step| !step.is_empty())
    );

    let dir = project.path().join("clickhouse/udfs/native_fn");
    let definition: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(dir.join("udf.json")).unwrap()).unwrap();
    assert_eq!(definition["type"], "executable_pool");
    assert_eq!(definition["runtime"], "native");
    for arch in ["amd64", "arm64"] {
        assert!(dir.join(arch).join(".gitkeep").is_file());
        assert!(!dir.join(arch).join("main").exists());
    }
    assert!(!dir.join("main").exists());
    assert!(!dir.join("main.py").exists());

    let rerun = run(
        project.path(),
        home.path(),
        &[
            "local",
            "udf",
            "init",
            "native_fn",
            "--runtime",
            "native",
            "--json",
        ],
    );
    let json = stdout_json(&rerun);
    assert_eq!(json["created"], serde_json::json!([]));
    assert!(json["next_step"].is_string());
}

#[test]
fn udf_init_native_warns_off_linux_that_only_cloud_can_run_it() {
    let project = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    let args = ["local", "udf", "init", "native_fn", "--runtime", "native"];
    let supported =
        cfg!(target_os = "linux") && matches!(std::env::consts::ARCH, "x86_64" | "aarch64");

    let mut json_args = args.to_vec();
    json_args.push("--json");
    let output = run(project.path(), home.path(), &json_args);
    let json = stdout_json(&output);
    assert!(output.stderr.is_empty(), "JSON mode prints no warning");
    let warnings = json["warnings"].as_array().unwrap();

    let human = run(project.path(), home.path(), &args);
    assert!(human.status.success());
    let stderr = String::from_utf8_lossy(&human.stderr);
    if supported {
        assert!(warnings.is_empty(), "{warnings:?}");
        assert!(stderr.is_empty(), "{stderr}");
    } else {
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        let warning = warnings[0].as_str().unwrap();
        assert!(warning.contains("cloud udf deploy"), "{warning}");
        assert_eq!(stderr, format!("Warning: {warning}\n"));
    }
}

#[test]
fn udf_init_human_output_lists_each_created_file() {
    let project = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();

    let output = run(
        project.path(),
        home.path(),
        &["local", "udf", "init", "my_fn"],
    );
    assert!(output.status.success());
    // A summary naming the UDF directory, then one line per created file.
    let stdout = String::from_utf8_lossy(&output.stdout);
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(lines.len(), 3, "{stdout}");
    assert!(lines[0].contains("clickhouse/udfs/my_fn"), "{stdout}");
    assert!(
        lines[1].ends_with(" clickhouse/udfs/my_fn/udf.json"),
        "{stdout}"
    );
    assert!(
        lines[2].ends_with(" clickhouse/udfs/my_fn/main.py"),
        "{stdout}"
    );
}

#[test]
fn udf_init_rejects_an_invalid_name_as_a_usage_error() {
    let project = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();

    let output = run(
        project.path(),
        home.path(),
        &["local", "udf", "init", "1abc"],
    );
    assert_eq!(output.status.code(), Some(2));
    assert!(!project.path().join("clickhouse").exists());
}

#[test]
fn udf_init_and_deploy_reject_an_overlong_name_before_writing() {
    let project = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    let name = "a".repeat(300);

    for args in [
        vec!["local", "udf", "init", name.as_str()],
        vec!["local", "udf", "deploy", name.as_str()],
        vec!["local", "udf", "remove", name.as_str()],
    ] {
        let output = run(project.path(), home.path(), &args);
        assert_eq!(output.status.code(), Some(2), "{args:?}");
        let stderr = String::from_utf8_lossy(&output.stderr);
        // The CLI's own length check names the offending length; the OS's
        // ENAMETOOLONG never surfaces.
        assert!(stderr.contains("300"), "{stderr}");
        assert!(!stderr.contains("File name too long"), "{stderr}");
    }
    assert!(!project.path().join("clickhouse").exists());
    assert!(!project.path().join(".clickhouse").exists());
}

#[test]
fn local_init_scaffold_includes_the_udfs_directory() {
    let project = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();

    let output = run(project.path(), home.path(), &["local", "init", "--json"]);
    let json = stdout_json(&output);
    assert_eq!(
        json["paths"],
        serde_json::json!([".clickhouse/", "clickhouse/", "postgres/"])
    );
    assert!(project.path().join("clickhouse/udfs/.gitkeep").is_file());
}

#[test]
fn udf_init_rejects_a_case_only_clash_with_an_existing_udf() {
    let project = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    assert!(
        run(
            project.path(),
            home.path(),
            &["local", "udf", "init", "rev"]
        )
        .status
        .success()
    );

    let output = run(
        project.path(),
        home.path(),
        &["local", "udf", "init", "Rev"],
    );
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("rev"));
    let entries: Vec<_> = std::fs::read_dir(project.path().join("clickhouse/udfs"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(entries, vec!["rev"]);
}
