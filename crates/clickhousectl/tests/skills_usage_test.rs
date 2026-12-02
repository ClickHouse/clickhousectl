//! Non-interactive selection errors use the post-parse usage path.
use std::process::{Command, Stdio};

#[test]
fn missing_selection_without_a_terminal_is_a_usage_error() {
    for flags in [
        vec![],
        vec!["--global"],
        vec!["--json"],
        vec!["--global", "--json"],
    ] {
        let dir = tempfile::tempdir().unwrap();
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_clickhousectl"));
        cmd.env_clear()
            .env("HOME", dir.path())
            .env("USERPROFILE", dir.path())
            .env("DO_NOT_TRACK", "1");
        #[cfg(windows)]
        if let Some(system_root) = std::env::var_os("SystemRoot") {
            cmd.env("SystemRoot", system_root);
        }
        let output = cmd
            .env("CHCTL_UPDATE_CHECK_TIMEOUT_MS", "0")
            .current_dir(dir.path())
            .arg("skills")
            .args(flags)
            .stdin(Stdio::null())
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(2));
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stderr.contains("Usage: clickhousectl skills"), "{stderr}");
        assert!(output.stdout.is_empty());
        assert!(!dir.path().join(".agents").exists());
    }
}
