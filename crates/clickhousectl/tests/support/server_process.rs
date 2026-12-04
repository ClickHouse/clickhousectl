//! Spawns a live `sleep` process from a server's data directory so PID liveness checks
//! treat it as a running ClickHouse server.

use std::path::Path;
use std::process::{Child, Command};

pub struct ServerProcess(Child);

impl ServerProcess {
    pub fn spawn(project: &Path, name: &str) -> Self {
        let data_dir = project.join(".clickhouse/servers").join(name).join("data");
        std::fs::create_dir_all(&data_dir).expect("create server data directory");
        let child = Command::new("sleep")
            .arg("60")
            .current_dir(&data_dir)
            .spawn()
            .expect("spawn the stand-in server process");
        Self(child)
    }

    pub fn pid(&self) -> u32 {
        self.0.id()
    }
}

impl Drop for ServerProcess {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
