// Stand-in ClickHouse binary compiled by `fake_clickhouse.rs` with plain `rustc` (std only).
//
// Environment:
// - FAKE_CLICKHOUSE_PID_FILE: append `<pid>|<role>|<ppid>|<cwd>` per process.
// - FAKE_CLICKHOUSE_WATCHDOG=1: re-exec `clickhouse-watchdog` (argv[0] rewritten) to supervise a child.
// - FAKE_CLICKHOUSE_IGNORE_SIGTERM=1: watchdog ignores SIGTERM instead of forwarding it.
// - FAKE_CLICKHOUSE_VERSION_OUTPUT: printed by `--version` (exits without recording or sleeping).

use std::env;
use std::fs::OpenOptions;
use std::io::Write;
use std::os::unix::process::CommandExt;
use std::process::Command;
use std::sync::atomic::{AtomicI32, Ordering};
use std::time::Duration;

extern "C" {
    fn signal(signum: i32, handler: usize) -> usize;
    fn kill(pid: i32, sig: i32) -> i32;
    fn getppid() -> i32;
    fn _exit(status: i32) -> !;
}

const SIGTERM: i32 = 15;
const SIG_DFL: usize = 0;
const SIG_IGN: usize = 1;
const ROLE: &str = "FAKE_CLICKHOUSE_ROLE";

static CHILD: AtomicI32 = AtomicI32::new(0);

extern "C" fn forward_sigterm(_: i32) {
    let child = CHILD.load(Ordering::SeqCst);
    unsafe {
        if child > 0 {
            kill(child, SIGTERM);
        }
        _exit(0);
    }
}

fn record(pid: u32, role: &str, ppid: u32) {
    let Some(path) = env::var_os("FAKE_CLICKHOUSE_PID_FILE") else {
        return;
    };
    let cwd = env::current_dir().unwrap_or_default();
    let line = format!("{pid}|{role}|{ppid}|{}\n", cwd.display());
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = file.write_all(line.as_bytes());
    }
}

fn sleep_forever() -> ! {
    loop {
        std::thread::sleep(Duration::from_secs(300));
    }
}

fn main() {
    if env::args().nth(1).as_deref() == Some("--version") {
        match env::var("FAKE_CLICKHOUSE_VERSION_OUTPUT") {
            Ok(output) => println!("{output}"),
            Err(_) => println!("ClickHouse local version 26.9.1.4242 (fake build)."),
        }
        return;
    }
    let ppid = unsafe { getppid() } as u32;
    match env::var(ROLE).as_deref() {
        Ok("watchdog") => watchdog(ppid),
        // A supervised server: its watchdog has already recorded it.
        Ok("server") => server(),
        _ if env::var("FAKE_CLICKHOUSE_WATCHDOG").as_deref() == Ok("1") => {
            let server_binary = env::current_exe().expect("own path");
            let watchdog_binary = server_binary.with_file_name("clickhouse-watchdog");
            let error = Command::new(watchdog_binary)
                .arg0("clickhouse-watchdog")
                .args(env::args_os().skip(1))
                .env(ROLE, "watchdog")
                .env("FAKE_CLICKHOUSE_SERVER_BINARY", server_binary)
                .exec();
            panic!("exec the fake watchdog: {error}");
        }
        _ => {
            record(std::process::id(), "server", ppid);
            server();
        }
    }
}

fn server() -> ! {
    // The watchdog's ignored SIGTERM would otherwise be inherited.
    unsafe {
        signal(SIGTERM, SIG_DFL);
    }
    sleep_forever()
}

fn watchdog(ppid: u32) -> ! {
    let ignore_sigterm = env::var("FAKE_CLICKHOUSE_IGNORE_SIGTERM").as_deref() == Ok("1");
    // Install signal handler before forking so SIGTERM never hits the default action.
    let handler = if ignore_sigterm {
        SIG_IGN
    } else {
        forward_sigterm as usize
    };
    unsafe {
        signal(SIGTERM, handler);
    }
    // Recorded before forking, so a test's cleanup can always reach it.
    let pid = std::process::id();
    record(pid, "watchdog", ppid);
    let mut child = Command::new(env::var_os("FAKE_CLICKHOUSE_SERVER_BINARY").expect("server"))
        .args(env::args_os().skip(1))
        .env(ROLE, "server")
        .spawn()
        .expect("spawn the fake server");
    CHILD.store(child.id() as i32, Ordering::SeqCst);
    // Recorded after storing CHILD so tests waiting on this record can safely send SIGTERM.
    record(child.id(), "server", pid);
    let _ = child.wait();
    unsafe { _exit(0) }
}
