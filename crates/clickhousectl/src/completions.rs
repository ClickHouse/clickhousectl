//! Dynamic shell completion.
//!
//! `completions <shell>` prints a hook that re-invokes the binary with
//! [`COMPLETE_ENV`] set on Tab. [`complete_if_requested`] runs first in `main`
//! before `.env`, telemetry, or update checks, so Tab stays offline and
//! side-effect-free. Value completers only read existing local state.

use std::io::Write;

use clap::CommandFactory;
#[cfg(unix)]
use clap_complete::CompletionCandidate;
use clap_complete::env::{Bash, EnvCompleter, Fish, Zsh};

use crate::cli::{Cli, CompletionShell, CompletionsArgs};
use crate::error::Result;
#[cfg(unix)]
use crate::local::server::Engine;

const COMPLETE_ENV: &str = "CHCTL_COMPLETE";
const BIN_NAMES: [&str; 2] = ["clickhousectl", "chctl"];

/// Handle a completion request and exit when [`COMPLETE_ENV`] is set.
/// Must run first in `main`, before any other thread reads the environment:
/// `clap_complete` removes the env var.
pub fn complete_if_requested() {
    clap_complete::CompleteEnv::with_factory(Cli::command)
        .var(COMPLETE_ENV)
        .complete();
}

pub fn run(args: CompletionsArgs) -> Result<()> {
    let mut hook = Vec::new();
    write_hook(args.shell, &mut hook)?;
    crate::stdout::stdout().write_all(&hook)?;
    Ok(())
}

/// Register each installed name via `PATH` rather than `current_exe()` so
/// self-updates or package manager moves do not break the hook.
fn write_hook(shell: CompletionShell, out: &mut dyn Write) -> std::io::Result<()> {
    let shell: &dyn EnvCompleter = match shell {
        CompletionShell::Bash => &Bash,
        CompletionShell::Zsh => &Zsh,
        CompletionShell::Fish => &Fish,
    };
    for name in BIN_NAMES {
        shell.write_registration(COMPLETE_ENV, name, name, name, out)?;
    }
    Ok(())
}

#[cfg(unix)]
pub fn installed_versions() -> Vec<CompletionCandidate> {
    crate::version_manager::list_installed_versions()
        .unwrap_or_default()
        .into_iter()
        .map(CompletionCandidate::new)
        .collect()
}

#[cfg(unix)]
pub fn clickhouse_servers() -> Vec<CompletionCandidate> {
    server_candidates(Engine::Clickhouse)
}

#[cfg(unix)]
pub fn postgres_servers() -> Vec<CompletionCandidate> {
    server_candidates(Engine::Postgres)
}

#[cfg(unix)]
fn server_candidates(engine: Engine) -> Vec<CompletionCandidate> {
    crate::local::server::completion_server_names(engine)
        .into_iter()
        .map(CompletionCandidate::new)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_hook_registers_every_installed_name_through_the_namespaced_variable() {
        for shell in [
            CompletionShell::Bash,
            CompletionShell::Zsh,
            CompletionShell::Fish,
        ] {
            let mut hook = Vec::new();
            write_hook(shell, &mut hook).unwrap();
            let hook = String::from_utf8(hook).unwrap();
            assert!(hook.contains(COMPLETE_ENV), "{shell:?}");
            for name in BIN_NAMES {
                assert!(
                    hook.split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
                        .any(|word| word == name),
                    "{shell:?} hook does not register {name}"
                );
            }
        }
    }
}
