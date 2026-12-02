//! Compiled stand-in ClickHouse binary for subprocess tests exercising native process discovery.
//!
//! Process discovery reads the native process table, where macOS names shell scripts after
//! their interpreter; compiling `fake_clickhouse_program.rs` with `rustc` yields a real
//! `clickhouse` executable. Processes append `<pid>|<role>|<ppid>|<cwd>` to
//! `FAKE_CLICKHOUSE_PID_FILE`.

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

const PROGRAM: &str = include_str!("fake_clickhouse_program.rs");

/// Compiles once per test process and caches on disk by source hash.
fn compiled() -> &'static Path {
    static BINARY: OnceLock<PathBuf> = OnceLock::new();
    BINARY.get_or_init(|| {
        let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("fake-clickhouse");
        std::fs::create_dir_all(&dir).expect("create the fake ClickHouse build directory");
        let binary = dir.join(format!("fake-clickhouse-{:016x}", fnv1a(PROGRAM)));
        if binary.exists() {
            return binary;
        }

        let source = dir.join(format!("fake_clickhouse_{}.rs", std::process::id()));
        let partial = dir.join(format!("fake-clickhouse.partial-{}", std::process::id()));
        std::fs::write(&source, PROGRAM).expect("write the fake ClickHouse source");
        let output = Command::new(rustc())
            .args(["--edition", "2021", "-C", "debuginfo=0", "-o"])
            .arg(&partial)
            .arg(&source)
            .output()
            .expect("run rustc for the fake ClickHouse");
        assert!(
            output.status.success(),
            "compiling the fake ClickHouse failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let _ = std::fs::remove_file(&source);
        // Atomic rename prevents concurrent test processes from observing a partial binary.
        std::fs::rename(&partial, &binary).expect("publish the fake ClickHouse");
        binary
    })
}

fn rustc() -> PathBuf {
    let beside_cargo = Path::new(env!("CARGO")).with_file_name("rustc");
    if beside_cargo.exists() {
        beside_cargo
    } else {
        PathBuf::from("rustc")
    }
}

fn fnv1a(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// Installs `clickhouse` and a sibling `clickhouse-watchdog` copy for watchdog mode.
pub fn install(path: &Path) {
    std::fs::create_dir_all(path.parent().expect("fake binary parent"))
        .expect("create fake version directory");
    for target in [
        path.to_path_buf(),
        path.with_file_name("clickhouse-watchdog"),
    ] {
        std::fs::copy(compiled(), &target).expect("install the fake ClickHouse");
        std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o755))
            .expect("make the fake ClickHouse executable");
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(dead_code)] // Not every test reads every field.
pub struct Record {
    pub pid: u32,
    pub role: String,
    pub ppid: u32,
    pub cwd: String,
}

pub fn records(pid_file: &Path) -> Vec<Record> {
    std::fs::read_to_string(pid_file)
        .unwrap_or_default()
        .lines()
        .filter_map(|line| {
            let mut fields = line.splitn(4, '|');
            Some(Record {
                pid: fields.next()?.parse().ok()?,
                role: fields.next()?.to_string(),
                ppid: fields.next()?.parse().ok()?,
                cwd: fields.next()?.to_string(),
            })
        })
        .collect()
}

/// SIGKILLs all processes recorded in `pid_file` on drop.
pub struct ProcessGuard {
    pub pid_file: PathBuf,
}

impl Drop for ProcessGuard {
    fn drop(&mut self) {
        for record in records(&self.pid_file) {
            if let Ok(pid) = i32::try_from(record.pid) {
                unsafe {
                    libc::kill(pid, libc::SIGKILL);
                }
            }
        }
    }
}
