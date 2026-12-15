//! Anonymous usage telemetry.
//!
//! - **Consent**: Homebrew-style first-run notice backed by `~/.clickhouse/telemetry.json`
//!   (written before printing so an unwritable dir stays silent). `telemetry enable`
//!   skips the notice; `DO_NOT_TRACK` overrides everything without writing or sending.
//!   Structured JSON failures defer a pending notice so stderr stays a single JSON value.
//! - **Privacy boundary**: Command paths, flags, positionals, and suggestions are
//!   [`DefName`]s constructible only from clap definitions; all other strings come
//!   from closed `&'static str` vocabularies ([`Outcome`], [`crate::failure`],
//!   [`crate::local::output::LocalErrorCode`], `is_ai_agent`). Argument values never enter.
//! - **Exec handoffs**: Native-client `exec()` paths (`clickhouse client`, host `psql`)
//!   validate launchability first, then call [`finalize_before_exec`] to record a
//!   censored `"exec_attempt"` sharing an exactly-once guard with [`finalize`].
//! - **Transport**: Spawns a detached `clickhousectl telemetry send` child with nulled
//!   stdio and never waits, so command latency is unaffected.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use crate::client_facts::{ClientFacts, env_truthy, real_env_lookup};
use crate::error::{Error, Result};
#[cfg(unix)]
use crate::local::output::LocalErrorCode;
use crate::paths;

const DOCS_URL: &str = "https://clickhouse.com/docs/concepts/features/interfaces/cli#telemetry";
const DEFAULT_ENDPOINT: &str = "https://chctl.clickhouse.com/v1/telemetry";
/// Overrides the ingest endpoint for integration tests and local worker dev.
const URL_ENV: &str = "CHCTL_TELEMETRY_URL";
const PAYLOAD_ENV: &str = "CHCTL_TELEMETRY_PAYLOAD";
/// When truthy, print the payload JSON to stderr instead of sending.
const DEBUG_ENV: &str = "CHCTL_TELEMETRY_DEBUG";
const DNT_ENV: &str = "DO_NOT_TRACK";

const SEND_TIMEOUT: Duration = Duration::from_secs(2);

/// Executable path snapshotted at startup by [`init`]. Resolved eagerly because
/// `update` replaces the binary on disk, causing lazy `/proc/self/exe` lookups
/// on Linux to resolve to `(deleted)` and drop the update's own telemetry event.
static EXE_PATH: OnceLock<PathBuf> = OnceLock::new();

pub fn init() {
    if let Ok(exe) = std::env::current_exe() {
        let _ = EXE_PATH.set(exe);
    }
}

/// Matches the ingest worker's 64-entry cap on `flags`.
const MAX_FLAGS: usize = 64;
const MAX_POSITIONALS: usize = 16;

#[derive(serde::Serialize, serde::Deserialize)]
struct StateFile {
    disabled: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    /// No `telemetry.json` yet; first-run notice not yet shown.
    Missing,
    Enabled,
    Disabled,
}

fn state_path() -> Option<PathBuf> {
    paths::base_dir().ok().map(|dir| dir.join("telemetry.json"))
}

/// Corrupt or unreadable state counts as `Disabled`, not `Missing`, so we neither
/// repeat the first-run notice nor send when consent is uncertain.
fn load_state_from(path: &Path) -> State {
    match std::fs::read_to_string(path) {
        Ok(contents) => match serde_json::from_str::<StateFile>(&contents) {
            Ok(state) if !state.disabled => State::Enabled,
            _ => State::Disabled,
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => State::Missing,
        Err(_) => State::Disabled,
    }
}

fn save_state_to(path: &Path, disabled: bool) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let json = serde_json::to_string(&StateFile { disabled })
        .expect("StateFile serialization cannot fail");
    std::fs::write(path, json)
}

type EnvLookup<'a> = &'a dyn Fn(&str) -> Option<String>;

mod def_name {
    /// Definition-owned command or arg name. The inner `String` is private to
    /// this module and production constructors accept only `&clap::Command` or
    /// `&clap::Arg`, preventing argv values from entering payloads.
    #[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, serde::Serialize)]
    #[serde(transparent)]
    pub(super) struct DefName(String);

    impl DefName {
        pub(super) fn command(cmd: &clap::Command) -> Self {
            Self(cmd.get_name().to_string())
        }

        pub(super) fn id(arg: &clap::Arg) -> Self {
            Self(arg.get_id().as_str().to_string())
        }

        pub(super) fn long(arg: &clap::Arg) -> Option<Self> {
            arg.get_long().map(|long| Self(long.to_string()))
        }

        pub(super) fn long_or_id(arg: &clap::Arg) -> Self {
            Self::long(arg).unwrap_or_else(|| Self::id(arg))
        }

        pub(super) fn as_str(&self) -> &str {
            &self.0
        }
    }

    /// Space-joined subcommand path (`""` at root).
    #[derive(Debug, Clone, Default, PartialEq, Eq)]
    pub(super) struct CommandPath(Vec<DefName>);

    impl CommandPath {
        pub(super) fn push(&mut self, cmd: &clap::Command) {
            self.0.push(DefName::command(cmd));
        }
    }

    impl std::fmt::Display for CommandPath {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            for (i, name) in self.0.iter().enumerate() {
                if i > 0 {
                    f.write_str(" ")?;
                }
                f.write_str(name.as_str())?;
            }
            Ok(())
        }
    }

    impl serde::Serialize for CommandPath {
        fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
            serializer.collect_str(self)
        }
    }

    #[cfg(test)]
    impl From<&str> for DefName {
        fn from(name: &str) -> Self {
            Self(name.to_string())
        }
    }

    #[cfg(test)]
    impl From<&str> for CommandPath {
        fn from(path: &str) -> Self {
            Self(path.split_whitespace().map(DefName::from).collect())
        }
    }

    #[cfg(test)]
    impl PartialEq<&str> for DefName {
        fn eq(&self, other: &&str) -> bool {
            self.0 == *other
        }
    }

    #[cfg(test)]
    impl PartialEq<&str> for CommandPath {
        fn eq(&self, other: &&str) -> bool {
            other.split(' ').eq(self.0.iter().map(DefName::as_str))
                || (other.is_empty() && self.0.is_empty())
        }
    }
}

use def_name::{CommandPath, DefName};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Outcome {
    Ok,
    Error,
    Cancelled,
    AuthRequired,
    #[cfg_attr(not(unix), allow(dead_code))]
    ExecAttempt,
    Help,
    Version,
    InvalidSubcommand,
    UnknownArgument,
    MissingSubcommand,
    MissingRequired,
    InvalidValue,
    OtherParseError,
}

impl Outcome {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::Error => "error",
            Self::Cancelled => "cancelled",
            Self::AuthRequired => "auth_required",
            Self::ExecAttempt => "exec_attempt",
            Self::Help => "help",
            Self::Version => "version",
            Self::InvalidSubcommand => "invalid_subcommand",
            Self::UnknownArgument => "unknown_argument",
            Self::MissingSubcommand => "missing_subcommand",
            Self::MissingRequired => "missing_required",
            Self::InvalidValue => "invalid_value",
            Self::OtherParseError => "other_parse_error",
        }
    }
}

impl serde::Serialize for Outcome {
    fn serialize<S: serde::Serializer>(
        &self,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

/// Wire payload matching the ingest worker contract (the worker renames
/// `ci` -> `is_ci` server-side). [`ClientFacts`] is flattened in place after
/// `suggestion` to preserve wire key order.
#[derive(Debug, serde::Serialize)]
struct Payload {
    command: CommandPath,
    flags: Vec<DefName>,
    /// Definition ids of `ValueSource::CommandLine` positional slots (presence
    /// only, excluding passthrough slots).
    positionals: Vec<DefName>,
    exit_code: i32,
    /// Closed outcome vocabulary. `"exec_attempt"` is censored (reached `exec()`,
    /// handed-over exit status unknown, `exit_code` fixed at 0).
    outcome: Outcome,
    /// Bare canonical definition name matching clap's "did you mean" suggestion,
    /// re-anchored to the command tree (no `--` prefix).
    suggestion: Option<DefName>,
    #[serde(flatten)]
    client: ClientFacts,
    /// Cloud failure stage from [`crate::failure::FailureStage`] (`"query_request"`, `"endpoint_upsert"`, …).
    #[serde(skip_serializing_if = "Option::is_none")]
    failure_stage: Option<&'static str>,
    /// Cloud failures use [`crate::failure::FailureKind`]; local failures use
    /// [`LocalErrorCode`] (with no `failure_stage`). Split by `command`.
    #[serde(skip_serializing_if = "Option::is_none")]
    failure_kind: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    http_status: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    retry_bucket: Option<&'static str>,
    /// Query API credential provisioning progress from [`crate::failure::ProvisioningState`].
    #[serde(skip_serializing_if = "Option::is_none")]
    provisioning_state: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    duration_bucket: Option<&'static str>,
}

/// Derive a dispatched outcome from `exit_code` when `outcome` was left `None`
/// by [`capture`]; parse errors, marked child exits, and `ExecAttempt` pass through.
fn dispatched_outcome(outcome: Option<Outcome>, exit_code: i32) -> Outcome {
    if let Some(outcome) = outcome {
        return outcome;
    }
    match exit_code {
        0 => Outcome::Ok,
        3 => Outcome::Cancelled,
        4 => Outcome::AuthRequired,
        _ => Outcome::Error,
    }
}

/// Drop recorded failure detail on non-failure and censored `ExecAttempt` outcomes.
fn admits_failure_detail(outcome: Outcome) -> bool {
    !matches!(
        outcome,
        Outcome::Ok | Outcome::ExecAttempt | Outcome::Help | Outcome::Version
    )
}

fn build_payload(
    invocation: &Invocation,
    exit_code: i32,
    env: EnvLookup<'_>,
    failure: Option<crate::failure::Snapshot>,
) -> Payload {
    let mut flags = invocation.flags.clone();
    flags.truncate(MAX_FLAGS);
    let mut positionals = invocation.positionals.clone();
    positionals.truncate(MAX_POSITIONALS);
    let outcome = dispatched_outcome(invocation.outcome, exit_code);
    let failure = failure.filter(|_| admits_failure_detail(outcome));
    let failure_kind = failure.map(|f| f.failure_kind);
    #[cfg(unix)]
    let failure_kind = failure_kind.or_else(|| {
        invocation
            .local_failure
            .filter(|_| admits_failure_detail(outcome))
            .map(LocalErrorCode::as_str)
    });
    Payload {
        command: invocation.command.clone(),
        flags,
        positionals,
        exit_code,
        outcome,
        suggestion: invocation.suggestion.clone(),
        client: ClientFacts::detect(env),
        failure_stage: failure.map(|f| f.failure_stage),
        failure_kind,
        http_status: failure.and_then(|f| f.http_status),
        retry_bucket: failure.map(|f| f.retry_bucket),
        provisioning_state: failure.and_then(|f| f.provisioning_state),
        duration_bucket: failure.and_then(|f| f.duration_bucket),
    }
}

/// Captured invocation shape (definition-owned names only, never values).
#[derive(Clone)]
pub struct Invocation {
    command: CommandPath,
    flags: Vec<DefName>,
    positionals: Vec<DefName>,
    outcome: Option<Outcome>,
    suggestion: Option<DefName>,
    #[cfg(unix)]
    local_failure: Option<LocalErrorCode>,
}

impl Invocation {
    /// Prevent a child process's exit code (e.g. 3 or 4) from being mapped to
    /// CLI-reserved outcomes like `Cancelled` or `AuthRequired`.
    pub fn mark_child_exit(&mut self) {
        self.outcome = Some(Outcome::Error);
    }

    #[cfg(unix)]
    pub fn mark_local_failure(&mut self, code: LocalErrorCode) {
        self.local_failure = Some(code);
    }
}

fn outcome_for_error(kind: clap::error::ErrorKind) -> Outcome {
    use clap::error::ErrorKind as K;
    match kind {
        K::DisplayHelp => Outcome::Help,
        K::DisplayVersion => Outcome::Version,
        K::InvalidSubcommand => Outcome::InvalidSubcommand,
        K::UnknownArgument => Outcome::UnknownArgument,
        // Bare invocations on commands with a required subcommand yield the
        // `DisplayHelpOnMissingArgumentOrSubcommand` variant.
        K::MissingSubcommand | K::DisplayHelpOnMissingArgumentOrSubcommand => {
            Outcome::MissingSubcommand
        }
        K::MissingRequiredArgument => Outcome::MissingRequired,
        K::InvalidValue | K::ValueValidation => Outcome::InvalidValue,
        _ => Outcome::OtherParseError,
    }
}

/// Re-anchor clap's "did you mean" to a definition in `root`. Clap sorts
/// multi-candidate lists by ascending similarity, so `.rev()` picks the best match.
fn suggestion_for_error(root: &clap::Command, error: &clap::Error) -> Option<DefName> {
    use clap::error::{ContextKind, ContextValue};
    [ContextKind::SuggestedSubcommand, ContextKind::SuggestedArg]
        .iter()
        .find_map(|kind| match error.get(*kind) {
            Some(ContextValue::String(s)) => resolve_suggestion(root, s),
            Some(ContextValue::Strings(s)) => {
                s.iter().rev().find_map(|s| resolve_suggestion(root, s))
            }
            _ => None,
        })
}

fn resolve_suggestion(root: &clap::Command, suggested: &str) -> Option<DefName> {
    find_defined_name(root, suggested.trim_start_matches('-'))
}

/// Search `cmd` for an arg long name or subcommand name/alias; aliases resolve
/// to their canonical command name so clap suggestions like `service` record `clickhouse`.
fn find_defined_name(cmd: &clap::Command, name: &str) -> Option<DefName> {
    cmd.get_arguments()
        .find(|a| a.get_long() == Some(name))
        .and_then(DefName::long)
        .or_else(|| {
            cmd.get_subcommands().find_map(|sub| {
                if sub.get_name() == name || sub.get_all_aliases().any(|alias| alias == name) {
                    Some(DefName::command(sub))
                } else {
                    find_defined_name(sub, name)
                }
            })
        })
}

/// Structurally excludes argv-forwarding / free-text slots (`last`,
/// `trailing_var_arg`, `allow_hyphen_values`) from [`Payload::positionals`]
/// so forwarded program args or free text are not recorded as CLI positionals.
fn is_passthrough_positional(arg: &clap::Arg) -> bool {
    arg.is_last_set() || arg.is_trailing_var_arg_set() || arg.is_allow_hyphen_values_set()
}

#[derive(Default)]
struct PositionalCursor {
    index: usize,
    values: usize,
    active: bool,
}

impl PositionalCursor {
    fn new() -> Self {
        Self {
            index: 1,
            ..Self::default()
        }
    }

    fn current<'a>(&self, cmd: &'a clap::Command) -> Option<&'a clap::Arg> {
        cmd.get_positionals()
            .find(|arg| arg.get_index() == Some(self.index) && !arg.is_last_set())
    }

    fn active_accepts(&self, cmd: &clap::Command, hyphenated: bool) -> bool {
        self.active
            && self.current(cmd).is_some_and(|arg| {
                !hyphenated || arg.is_allow_hyphen_values_set() || arg.is_trailing_var_arg_set()
            })
    }

    fn inactive_accepts_hyphen(&self, cmd: &clap::Command) -> bool {
        !self.active
            && self
                .current(cmd)
                .is_some_and(clap::Arg::is_allow_hyphen_values_set)
    }

    fn consume(
        &mut self,
        cmd: &clap::Command,
        token: &str,
        seen: &mut std::collections::BTreeSet<DefName>,
    ) -> bool {
        let Some(arg) = self.current(cmd) else {
            return false;
        };
        if arg
            .get_value_terminator()
            .is_some_and(|terminator| terminator.as_str() == token)
        {
            // A terminator token fills no slot: nothing to record.
            self.index += 1;
            self.values = 0;
            self.active = false;
            return true;
        }

        if !is_passthrough_positional(arg) {
            seen.insert(DefName::id(arg));
        }
        self.values += 1;
        self.active = true;
        let max_values = arg.get_num_args().map_or(1, |range| range.max_values());
        if self.values >= max_values {
            self.index += 1;
            self.values = 0;
            self.active = false;
        }
        true
    }

    fn interrupt(&mut self) {
        self.active = false;
    }
}

fn find_short_arg<'a>(stack: &[&'a clap::Command], ch: char) -> Option<&'a clap::Arg> {
    stack.iter().rev().find_map(|cmd| {
        cmd.get_arguments().find(|arg| {
            arg.get_short() == Some(ch)
                || arg
                    .get_all_short_aliases()
                    .is_some_and(|aliases| aliases.contains(&ch))
        })
    })
}

/// Whether clap can resolve a short cluster without treating it as a
/// hyphenated positional value. A value-taking short owns the token's suffix.
fn short_cluster_is_defined(stack: &[&clap::Command], cluster: &str) -> bool {
    for ch in cluster.chars() {
        let Some(arg) = find_short_arg(stack, ch) else {
            return false;
        };
        if arg.get_action().takes_values() {
            return true;
        }
    }
    true
}

/// Capture definition-owned command path, `ValueSource::CommandLine` flag names,
/// and non-passthrough positional ids from `matches` without reading any values.
pub fn capture(root: &clap::Command, matches: &clap::ArgMatches) -> Invocation {
    use clap::parser::ValueSource;

    let mut path = CommandPath::default();
    // Ancestors innermost-last so propagated global args resolve to their defining command.
    let mut stack: Vec<&clap::Command> = vec![root];
    let mut flags = std::collections::BTreeSet::new();
    let mut positionals = std::collections::BTreeSet::new();
    let mut current = matches;
    loop {
        for id in current.ids() {
            // `value_source` panics on global ids propagated upward into an ancestor
            // that doesn't define them; skip here and capture at the defining level.
            if !matches!(current.try_contains_id(id.as_str()), Ok(true)) {
                continue;
            }
            if current.value_source(id.as_str()) != Some(ValueSource::CommandLine) {
                continue;
            }
            // Skip arg-group ids that have no `Arg` definition.
            let Some(arg) = stack
                .iter()
                .rev()
                .find_map(|cmd| cmd.get_arguments().find(|a| a.get_id() == id))
            else {
                continue;
            };
            if arg.is_positional() {
                if !is_passthrough_positional(arg) {
                    positionals.insert(DefName::id(arg));
                }
                continue;
            }
            flags.insert(DefName::long_or_id(arg));
        }
        let Some((name, sub_matches)) = current.subcommand() else {
            break;
        };
        let Some(sub_cmd) = stack
            .last()
            .expect("stack starts non-empty and only grows")
            .find_subcommand(name)
        else {
            break;
        };
        path.push(sub_cmd);
        stack.push(sub_cmd);
        current = sub_matches;
    }
    Invocation {
        command: path,
        flags: flags.into_iter().collect(),
        positionals: positionals.into_iter().collect(),
        outcome: None,
        suggestion: None,
        #[cfg(unix)]
        local_failure: None,
    }
}

/// Best-effort capture from raw `argv` when clap parsing failed (help, version,
/// or usage error). Walks tokens against `root`, recording only [`DefName`]s
/// from matched definitions and stopping at `--` or the first unmatched token
/// (typos may be accidentally pasted secrets).
pub fn capture_lossy(
    root: &mut clap::Command,
    argv: &[std::ffi::OsString],
    error: &clap::Error,
) -> Invocation {
    // Materialize implicit `--help`/`-h` and `--version`/`-V` definitions.
    root.build();

    let mut stack: Vec<&clap::Command> = vec![root];
    let mut path = CommandPath::default();
    let mut flags = std::collections::BTreeSet::new();
    let mut positionals = std::collections::BTreeSet::new();
    let mut tokens = argv.iter().skip(1);
    let mut positional = PositionalCursor::new();
    'walk: while let Some(token) = tokens.next() {
        let Some(token) = token.to_str() else { break };
        if token == "--" {
            break;
        }
        let hyphenated = token.starts_with('-') && token != "-";
        let current = stack.last().expect("stack starts non-empty and only grows");
        // An active multi-value positional owns subsequent values (including
        // flag-like tokens when `allow_hyphen_values` or `trailing_var_arg` is set).
        if positional.active_accepts(current, hyphenated) {
            positional.consume(current, token, &mut positionals);
            continue;
        }
        if let Some(rest) = token.strip_prefix("--") {
            let (name, has_inline_value) = match rest.split_once('=') {
                Some((name, _value)) => (name, true),
                None => (rest, false),
            };
            let Some(arg) = stack.iter().rev().find_map(|cmd| {
                cmd.get_arguments().find(|a| {
                    a.get_long() == Some(name)
                        || a.get_all_aliases()
                            .is_some_and(|aliases| aliases.contains(&name))
                })
            }) else {
                if positional.inactive_accepts_hyphen(current) {
                    positional.consume(current, token, &mut positionals);
                    continue;
                }
                break;
            };
            positional.interrupt();
            flags.extend(DefName::long(arg));
            // Skip the flag's value token so it cannot match a sibling subcommand.
            if !has_inline_value
                && arg.get_action().takes_values()
                && tokens.next().is_some_and(|value| value == "--")
            {
                break;
            }
        } else if let Some(cluster) = token.strip_prefix('-').filter(|rest| !rest.is_empty()) {
            // Short clusters (`-F`, `-Fv`, `-p9000`); bare `-` falls through as non-flag.
            if positional.inactive_accepts_hyphen(current)
                && !short_cluster_is_defined(&stack, cluster)
            {
                positional.consume(current, token, &mut positionals);
                continue;
            }
            positional.interrupt();
            for (i, ch) in cluster.char_indices() {
                let Some(arg) = find_short_arg(&stack, ch) else {
                    break 'walk;
                };
                flags.insert(DefName::long_or_id(arg));
                if arg.get_action().takes_values() {
                    // Discard attached value suffix, or skip the next token if unattached.
                    if cluster[i + ch.len_utf8()..].is_empty()
                        && tokens.next().is_some_and(|value| value == "--")
                    {
                        break 'walk;
                    }
                    break;
                }
            }
        } else if let Some(sub) = stack
            .last()
            .expect("stack starts non-empty and only grows")
            .find_subcommand(token)
        {
            path.push(sub);
            stack.push(sub);
            positional = PositionalCursor::new();
        } else if positional.consume(current, token, &mut positionals) {
            continue;
        } else {
            break;
        }
    }
    Invocation {
        command: path,
        flags: flags.into_iter().collect(),
        positionals: positionals.into_iter().collect(),
        outcome: Some(outcome_for_error(error.kind())),
        suggestion: suggestion_for_error(root, error),
        #[cfg(unix)]
        local_failure: None,
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Action {
    Silent,
    Notice,
    Send(String),
    Debug(String),
}

fn decide(
    path: &Path,
    invocation: &Invocation,
    exit_code: i32,
    env: EnvLookup<'_>,
    failure: Option<crate::failure::Snapshot>,
) -> Action {
    if env_truthy(env(DNT_ENV)) {
        return Action::Silent;
    }
    match load_state_from(path) {
        State::Missing => {
            // Write marker before showing the notice so an unwritable dir stays
            // silent rather than repeating the notice or sending unannounced.
            if save_state_to(path, false).is_ok() {
                Action::Notice
            } else {
                Action::Silent
            }
        }
        State::Disabled => Action::Silent,
        State::Enabled => {
            let json = serde_json::to_string(&build_payload(invocation, exit_code, env, failure))
                .expect("Payload serialization cannot fail");
            if env_truthy(env(DEBUG_ENV)) {
                Action::Debug(json)
            } else {
                Action::Send(json)
            }
        }
    }
}

/// Stashed by `main` before dispatch so [`finalize_before_exec`] can record
/// the invocation without threading it through handler signatures.
#[cfg(unix)]
static STASHED_INVOCATION: OnceLock<Invocation> = OnceLock::new();

#[cfg(unix)]
pub fn stash_invocation(invocation: Invocation) {
    let _ = STASHED_INVOCATION.set(invocation);
}

/// Exactly-once guard shared by [`finalize`] and [`finalize_before_exec`] so a
/// failed `exec()` that returns to `main`'s tail does not emit a second event.
static FINALIZED: AtomicBool = AtomicBool::new(false);

fn claim(guard: &AtomicBool) -> bool {
    !guard.swap(true, Ordering::SeqCst)
}

#[cfg(any(unix, test))]
fn exec_attempt_invocation(stashed: &Invocation) -> Invocation {
    Invocation {
        outcome: Some(Outcome::ExecAttempt),
        ..stashed.clone()
    }
}

/// End-of-`main` telemetry hook (never errors or waits on network). When
/// `defer_first_run_notice` is set, leaves `Missing` untouched for a later human run.
pub fn finalize(invocation: Invocation, exit_code: i32, defer_first_run_notice: bool) {
    if !claim(&FINALIZED) {
        return;
    }
    finalize_inner(&invocation, exit_code, defer_first_run_notice);
}

/// Pre-`exec()` hook for native-client handoffs (`clickhouse client`, host
/// `psql`). Records censored `"exec_attempt"` once; call only after all
/// pre-flight launch checks so detectable failures remain normal error events.
#[cfg(unix)]
pub fn finalize_before_exec() {
    let Some(stashed) = STASHED_INVOCATION.get() else {
        return;
    };
    if !claim(&FINALIZED) {
        return;
    }
    finalize_inner(&exec_attempt_invocation(stashed), 0, false);
}

fn finalize_inner(invocation: &Invocation, exit_code: i32, defer_first_run_notice: bool) {
    let Some(path) = state_path() else { return };
    if defer_first_run_notice && load_state_from(&path) == State::Missing {
        return;
    }
    match decide(
        &path,
        invocation,
        exit_code,
        &real_env_lookup,
        crate::failure::snapshot(),
    ) {
        Action::Silent => {}
        Action::Notice => print_first_run_notice(),
        Action::Debug(_) if defer_first_run_notice => {}
        Action::Debug(json) => eprintln!("{json}"),
        Action::Send(json) => spawn_send_child(&json),
    }
}

/// Printed to stderr regardless of TTY so agent/non-interactive usage still
/// sees it exactly once (stdout stays machine-parseable).
fn print_first_run_notice() {
    eprintln!(
        "\nNote: clickhousectl collects anonymous usage data to help improve the CLI:\n\
         command name, flag and argument names (never their values), success/failure\n\
         with bounded failure categories, version, OS/arch, and CI/agent detection.\n\
         No user or machine IDs.\n\
         Nothing was sent this run.\n\
         Opt out: `clickhousectl telemetry disable` or DO_NOT_TRACK=1.\n\
         Details: {DOCS_URL}"
    );
}

/// Spawn a detached `telemetry send` child using the startup [`EXE_PATH`]
/// snapshot (after `update`, this invokes the newly installed binary).
fn spawn_send_child(payload_json: &str) {
    use std::process::{Command, Stdio};

    let Some(exe) = EXE_PATH.get() else {
        return;
    };
    let mut command = Command::new(exe);
    command
        .args(["telemetry", "send"])
        .env(PAYLOAD_ENV, payload_json)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::io::AsRawHandle;
        use std::os::windows::process::CommandExt;
        use windows_sys::Win32::Foundation::{
            HANDLE_FLAG_INHERIT, INVALID_HANDLE_VALUE, SetHandleInformation,
        };
        use windows_sys::Win32::System::Threading::{CREATE_NEW_PROCESS_GROUP, CREATE_NO_WINDOW};

        // Rust's Windows `Command::spawn` passes `bInheritHandles = TRUE`, so
        // `Stdio::null()` alone does not prevent the child from inheriting the
        // parent's piped stdout/stderr handles and blocking captured callers
        // until the POST finishes. Clear inheritance on our stdio handles right
        // before spawning (this runs at process exit after flushing).
        for handle in [
            std::io::stdin().as_raw_handle(),
            std::io::stdout().as_raw_handle(),
            std::io::stderr().as_raw_handle(),
        ] {
            if !handle.is_null() && handle != INVALID_HANDLE_VALUE {
                // SAFETY: `handle` is one of this process's live standard
                // handles; clearing HANDLE_FLAG_INHERIT only prevents future
                // child processes from inheriting it.
                unsafe {
                    SetHandleInformation(handle, HANDLE_FLAG_INHERIT, 0);
                }
            }
        }
        command.creation_flags(CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP);
    }
    let _ = command.spawn();
}

/// Hidden `telemetry send` child: fire one best-effort POST and exit.
pub async fn run_child_send() {
    let Ok(payload) = std::env::var(PAYLOAD_ENV) else {
        return;
    };
    let url = std::env::var(URL_ENV).unwrap_or_else(|_| DEFAULT_ENDPOINT.to_string());
    let timeout =
        crate::timing::duration_override(crate::timing::TELEMETRY_SEND_TIMEOUT_ENV, SEND_TIMEOUT);
    // Plain `client_builder`, never `clickhouse_client_builder`: anonymous
    // telemetry must not send agent session/trace correlation headers.
    let Ok(client) = crate::http::client_builder().timeout(timeout).build() else {
        return;
    };
    let _ = client
        .post(&url)
        .header(reqwest::header::CONTENT_TYPE, "application/json")
        .body(payload)
        .send()
        .await;
}

#[derive(serde::Serialize)]
#[serde(rename_all = "snake_case")]
enum TelemetryPreference {
    Unavailable,
    Unconfigured,
    Enabled,
    Disabled,
}

#[derive(serde::Serialize)]
#[serde(rename_all = "snake_case")]
enum TelemetryReason {
    DoNotTrack,
    HomeUnavailable,
    Unconfigured,
    PreferenceEnabled,
    PreferenceDisabled,
}

#[derive(serde::Serialize)]
struct TelemetryStatus {
    preference: TelemetryPreference,
    enabled: bool,
    reason: TelemetryReason,
    #[serde(skip_serializing_if = "Option::is_none")]
    config_path: Option<PathBuf>,
}

impl TelemetryStatus {
    fn read(config_path: Option<PathBuf>, do_not_track: bool) -> Self {
        let preference = match config_path.as_deref().map(load_state_from) {
            None => TelemetryPreference::Unavailable,
            Some(State::Missing) => TelemetryPreference::Unconfigured,
            Some(State::Enabled) => TelemetryPreference::Enabled,
            Some(State::Disabled) => TelemetryPreference::Disabled,
        };
        let reason = if do_not_track {
            TelemetryReason::DoNotTrack
        } else {
            match preference {
                TelemetryPreference::Unavailable => TelemetryReason::HomeUnavailable,
                TelemetryPreference::Unconfigured => TelemetryReason::Unconfigured,
                TelemetryPreference::Enabled => TelemetryReason::PreferenceEnabled,
                TelemetryPreference::Disabled => TelemetryReason::PreferenceDisabled,
            }
        };
        Self {
            preference,
            enabled: matches!(reason, TelemetryReason::PreferenceEnabled),
            reason,
            config_path,
        }
    }
}

fn print_json_status(action: &'static str) -> Result<()> {
    #[derive(serde::Serialize)]
    struct Output {
        action: &'static str,
        #[serde(flatten)]
        status: TelemetryStatus,
    }
    let output = Output {
        action,
        status: TelemetryStatus::read(state_path(), env_truthy(real_env_lookup(DNT_ENV))),
    };
    println!("{}", serde_json::to_string_pretty(&output)?);
    Ok(())
}

pub fn run_command(cmd: crate::cli::TelemetryCommands, json: bool) -> Result<()> {
    use crate::cli::TelemetryCommands;

    match cmd {
        TelemetryCommands::Enable => {
            set_disabled(false)?;
            if json {
                return print_json_status("enable");
            }
            println!("Telemetry enabled.");
            // Preference is persisted, but DNT still overrides it at runtime.
            if env_truthy(real_env_lookup(DNT_ENV)) {
                eprintln!(
                    "Note: the DO_NOT_TRACK environment variable is set; telemetry will remain silent while it is set."
                );
            }
            Ok(())
        }
        TelemetryCommands::Disable => {
            set_disabled(true)?;
            if json {
                return print_json_status("disable");
            }
            println!("Telemetry disabled.");
            Ok(())
        }
        TelemetryCommands::Status => {
            if json {
                return print_json_status("status");
            }
            print_status();
            Ok(())
        }
        TelemetryCommands::Send => unreachable!("handled before dispatch in main"),
    }
}

fn set_disabled(disabled: bool) -> Result<()> {
    let path = state_path().ok_or_else(|| {
        Error::Io(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "Could not determine home directory",
        ))
    })?;
    save_state_to(&path, disabled).map_err(Error::Io)
}

fn print_status() {
    if env_truthy(real_env_lookup(DNT_ENV)) {
        println!("Telemetry is disabled (DO_NOT_TRACK environment variable is set).");
        return;
    }
    let Some(path) = state_path() else {
        println!("Telemetry is disabled (could not determine home directory).");
        return;
    };
    match load_state_from(&path) {
        State::Missing => {
            println!("Telemetry is not yet configured; nothing has been sent.");
        }
        State::Disabled => {
            println!("Telemetry is disabled ({}).", path.display());
        }
        State::Enabled => {
            println!(
                "Telemetry is enabled. Disable with `clickhousectl telemetry disable` or DO_NOT_TRACK=1.\nDetails: {DOCS_URL}"
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    #[test]
    fn json_status_reports_unavailable_home_without_a_config_path() {
        let status = TelemetryStatus::read(None, false);
        let value = serde_json::to_value(status).unwrap();
        assert_eq!(value["preference"], "unavailable");
        assert_eq!(value["enabled"], false);
        assert_eq!(value["reason"], "home_unavailable");
        assert!(value.get("config_path").is_none());
    }

    fn env_of(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let map: std::collections::HashMap<String, String> = pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        move |key: &str| map.get(key).cloned()
    }

    fn invocation() -> Invocation {
        Invocation {
            command: "local list".into(),
            flags: vec!["json".into()],
            positionals: vec![],
            outcome: None,
            suggestion: None,
            #[cfg(unix)]
            local_failure: None,
        }
    }

    #[test]
    fn env_truthy_truth_table() {
        assert!(!env_truthy(None));
        assert!(!env_truthy(Some("".into())));
        assert!(!env_truthy(Some("0".into())));
        assert!(!env_truthy(Some("false".into())));
        assert!(env_truthy(Some("1".into())));
        assert!(env_truthy(Some("true".into())));
        assert!(env_truthy(Some("anything".into())));
    }

    #[test]
    fn do_not_track_wins_over_everything() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("telemetry.json");
        save_state_to(&path, false).unwrap();
        let env = env_of(&[("DO_NOT_TRACK", "1")]);
        assert_eq!(decide(&path, &invocation(), 0, &env, None), Action::Silent);
    }

    #[test]
    fn do_not_track_prevents_first_run_marker() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("telemetry.json");
        let env = env_of(&[("DO_NOT_TRACK", "1")]);
        assert_eq!(decide(&path, &invocation(), 0, &env, None), Action::Silent);
        assert!(!path.exists(), "DNT must not write the marker file");
    }

    #[test]
    fn first_run_writes_marker_and_notices_without_sending() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("telemetry.json");
        let env = env_of(&[]);
        assert_eq!(decide(&path, &invocation(), 0, &env, None), Action::Notice);
        let contents = std::fs::read_to_string(&path).unwrap();
        assert_eq!(contents, r#"{"disabled":false}"#);
    }

    #[test]
    fn unwritable_dir_fails_open_to_silent() {
        let dir = tempfile::tempdir().unwrap();
        let blocker = dir.path().join("blocker");
        std::fs::write(&blocker, "").unwrap();
        let path = blocker.join("telemetry.json");
        let env = env_of(&[]);
        assert_eq!(decide(&path, &invocation(), 0, &env, None), Action::Silent);
        assert_eq!(decide(&path, &invocation(), 0, &env, None), Action::Silent);
    }

    #[test]
    fn disabled_state_is_silent() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("telemetry.json");
        save_state_to(&path, true).unwrap();
        let env = env_of(&[]);
        assert_eq!(decide(&path, &invocation(), 0, &env, None), Action::Silent);
    }

    #[test]
    fn corrupt_state_file_is_treated_as_disabled() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("telemetry.json");
        std::fs::write(&path, "not json{{").unwrap();
        assert_eq!(load_state_from(&path), State::Disabled);
        let env = env_of(&[]);
        assert_eq!(decide(&path, &invocation(), 0, &env, None), Action::Silent);
    }

    #[test]
    fn enabled_state_sends_payload() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("telemetry.json");
        save_state_to(&path, false).unwrap();
        let env = env_of(&[("CI", "1")]);
        let Action::Send(json) = decide(&path, &invocation(), 4, &env, None) else {
            panic!("expected Send");
        };
        let value: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(value["command"], "local list");
        assert_eq!(value["flags"], serde_json::json!(["json"]));
        assert_eq!(value["positionals"], serde_json::json!([]));
        assert_eq!(value["exit_code"], 4);
        assert_eq!(value["outcome"], "auth_required");
        assert_eq!(value["suggestion"], serde_json::Value::Null);
        assert_eq!(value["ci"], true);
        assert_eq!(value["version"], crate::build_info::VERSION);
        assert_eq!(value["os"], std::env::consts::OS);
        assert_eq!(value["arch"], std::env::consts::ARCH);
    }

    #[test]
    fn dispatched_outcome_derives_from_the_exit_code() {
        assert_eq!(dispatched_outcome(None, 0), Outcome::Ok);
        assert_eq!(dispatched_outcome(None, 1), Outcome::Error);
        assert_eq!(dispatched_outcome(None, 2), Outcome::Error);
        assert_eq!(dispatched_outcome(None, 3), Outcome::Cancelled);
        assert_eq!(dispatched_outcome(None, 4), Outcome::AuthRequired);
        assert_eq!(dispatched_outcome(None, 5), Outcome::Error);
        let mut child = invocation();
        child.mark_child_exit();
        assert_eq!(dispatched_outcome(child.outcome, 3), Outcome::Error);
        assert_eq!(dispatched_outcome(child.outcome, 4), Outcome::Error);
        assert_eq!(
            dispatched_outcome(Some(Outcome::UnknownArgument), 2),
            Outcome::UnknownArgument
        );
        assert_eq!(
            dispatched_outcome(Some(Outcome::ExecAttempt), 0),
            Outcome::ExecAttempt
        );
    }

    fn decided_outcome(invocation: &Invocation, exit_code: i32) -> String {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("telemetry.json");
        save_state_to(&path, false).unwrap();
        let Action::Send(json) = decide(&path, invocation, exit_code, &env_of(&[]), None) else {
            panic!("expected Send");
        };
        let value: serde_json::Value = serde_json::from_str(&json).unwrap();
        value["outcome"].as_str().unwrap().to_string()
    }

    #[test]
    fn dispatched_payload_outcomes_track_the_exit_code() {
        assert_eq!(decided_outcome(&invocation(), 0), "ok");
        assert_eq!(decided_outcome(&invocation(), 1), "error");
        assert_eq!(decided_outcome(&invocation(), 3), "cancelled");
    }

    #[test]
    fn lossy_payload_outcome_is_not_rewritten_by_the_exit_code() {
        let inv = Invocation {
            command: "local".into(),
            flags: vec![],
            positionals: vec![],
            outcome: Some(Outcome::UnknownArgument),
            suggestion: None,
            #[cfg(unix)]
            local_failure: None,
        };
        assert_eq!(decided_outcome(&inv, 2), "unknown_argument");
    }

    #[test]
    fn debug_env_prints_instead_of_sending() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("telemetry.json");
        save_state_to(&path, false).unwrap();
        let env = env_of(&[("CHCTL_TELEMETRY_DEBUG", "1")]);
        assert!(matches!(
            decide(&path, &invocation(), 0, &env, None),
            Action::Debug(_)
        ));
    }

    #[test]
    fn payload_serializes_exactly_the_wire_fields() {
        let payload = build_payload(&invocation(), 0, &env_of(&[]), None);
        let value = serde_json::to_value(&payload).unwrap();
        let keys: Vec<&str> = value
            .as_object()
            .unwrap()
            .keys()
            .map(|k| k.as_str())
            .collect();
        assert_eq!(
            keys,
            [
                "command",
                "flags",
                "positionals",
                "exit_code",
                "outcome",
                "suggestion",
                "is_agent",
                "agent",
                "ci",
                "version",
                "os",
                "arch"
            ],
            "an unclassified event carries no failure keys at all — not even null"
        );
        assert_eq!(
            value["is_agent"].as_bool().unwrap(),
            !value["agent"].is_null()
        );
    }

    fn failure_snapshot() -> crate::failure::Snapshot {
        crate::failure::Snapshot {
            failure_stage: "key_create",
            failure_kind: "rate_limited",
            http_status: Some(429),
            retry_bucket: "3_5",
            provisioning_state: Some("provisioning"),
            duration_bucket: Some("lt_30s"),
        }
    }

    #[test]
    fn classified_failure_serializes_exactly_the_documented_wire_fields() {
        let payload = build_payload(&invocation(), 1, &env_of(&[]), Some(failure_snapshot()));
        let value = serde_json::to_value(&payload).unwrap();
        let keys: Vec<&str> = value
            .as_object()
            .unwrap()
            .keys()
            .map(|k| k.as_str())
            .collect();
        assert_eq!(
            keys,
            [
                "command",
                "flags",
                "positionals",
                "exit_code",
                "outcome",
                "suggestion",
                "is_agent",
                "agent",
                "ci",
                "version",
                "os",
                "arch",
                "failure_stage",
                "failure_kind",
                "http_status",
                "retry_bucket",
                "provisioning_state",
                "duration_bucket",
            ]
        );
        assert_eq!(value["outcome"], "error");
        assert_eq!(value["failure_stage"], "key_create");
        assert_eq!(value["failure_kind"], "rate_limited");
        assert_eq!(value["http_status"], 429);
        assert_eq!(value["retry_bucket"], "3_5");
        assert_eq!(value["provisioning_state"], "provisioning");
        assert_eq!(value["duration_bucket"], "lt_30s");
    }

    #[cfg(unix)]
    fn local_failure(code: LocalErrorCode) -> Invocation {
        let mut inv = invocation();
        inv.mark_local_failure(code);
        inv
    }

    #[cfg(unix)]
    #[test]
    fn local_failure_code_is_the_failure_kind_without_cloud_detail() {
        let inv = local_failure(LocalErrorCode::UdfRejected);
        let value = serde_json::to_value(build_payload(&inv, 1, &env_of(&[]), None)).unwrap();
        let object = value.as_object().unwrap();
        assert_eq!(object["outcome"], "error");
        assert_eq!(object["failure_kind"], "udf_rejected");
        for key in [
            "failure_stage",
            "http_status",
            "retry_bucket",
            "provisioning_state",
            "duration_bucket",
        ] {
            assert!(
                !object.contains_key(key),
                "{key} on a local failure: {value}"
            );
        }
    }

    #[cfg(unix)]
    #[test]
    fn local_failure_code_is_dropped_where_failure_detail_is() {
        for (inv, exit_code) in [
            (local_failure(LocalErrorCode::IoError), 0),
            (
                exec_attempt_invocation(&local_failure(LocalErrorCode::IoError)),
                0,
            ),
        ] {
            let value =
                serde_json::to_value(build_payload(&inv, exit_code, &env_of(&[]), None)).unwrap();
            assert!(value.get("failure_kind").is_none(), "{value}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_recorded_cloud_classification_wins_over_a_local_code() {
        let inv = local_failure(LocalErrorCode::LocalError);
        let value = serde_json::to_value(build_payload(
            &inv,
            1,
            &env_of(&[]),
            Some(failure_snapshot()),
        ))
        .unwrap();
        assert_eq!(value["failure_kind"], "rate_limited");
        assert_eq!(value["failure_stage"], "key_create");
    }

    #[test]
    fn absent_classification_details_are_omitted_not_nulled() {
        let payload = build_payload(
            &invocation(),
            1,
            &env_of(&[]),
            Some(crate::failure::Snapshot {
                failure_stage: "sql_input",
                failure_kind: "other",
                http_status: None,
                retry_bucket: "0",
                provisioning_state: None,
                duration_bucket: None,
            }),
        );
        let value = serde_json::to_value(&payload).unwrap();
        let object = value.as_object().unwrap();
        assert_eq!(object["failure_stage"], "sql_input");
        assert_eq!(object["failure_kind"], "other");
        assert_eq!(object["retry_bucket"], "0");
        for key in ["http_status", "provisioning_state", "duration_bucket"] {
            assert!(
                !object.contains_key(key),
                "{key} must be omitted when absent, not sent as null: {value}"
            );
        }
    }

    #[test]
    fn failure_detail_rides_only_on_failure_outcomes() {
        assert!(admits_failure_detail(Outcome::Error));
        assert!(admits_failure_detail(Outcome::AuthRequired));
        assert!(admits_failure_detail(Outcome::Cancelled));
        assert!(admits_failure_detail(Outcome::UnknownArgument));
        assert!(!admits_failure_detail(Outcome::Ok));
        assert!(!admits_failure_detail(Outcome::ExecAttempt));
        assert!(!admits_failure_detail(Outcome::Help));
        assert!(!admits_failure_detail(Outcome::Version));
    }

    #[test]
    fn a_successful_or_censored_event_never_carries_failure_detail() {
        for (inv, exit_code) in [
            (invocation(), 0),
            (exec_attempt_invocation(&invocation()), 0),
            (
                Invocation {
                    outcome: Some(Outcome::Help),
                    ..invocation()
                },
                0,
            ),
        ] {
            let payload = build_payload(&inv, exit_code, &env_of(&[]), Some(failure_snapshot()));
            let value = serde_json::to_value(&payload).unwrap();
            let object = value.as_object().unwrap();
            for key in [
                "failure_stage",
                "failure_kind",
                "http_status",
                "retry_bucket",
                "provisioning_state",
                "duration_bucket",
            ] {
                assert!(
                    !object.contains_key(key),
                    "outcome {} must carry no {key}: {value}",
                    object["outcome"]
                );
            }
        }
    }

    #[test]
    fn flags_truncated_to_worker_cap() {
        let inv = Invocation {
            command: "x".into(),
            flags: (0..100)
                .map(|i| format!("flag-{i}").as_str().into())
                .collect(),
            positionals: (0..100)
                .map(|i| format!("pos-{i}").as_str().into())
                .collect(),
            outcome: None,
            suggestion: None,
            #[cfg(unix)]
            local_failure: None,
        };
        let payload = build_payload(&inv, 0, &env_of(&[]), None);
        assert_eq!(payload.flags.len(), MAX_FLAGS);
        assert_eq!(payload.positionals.len(), MAX_POSITIONALS);
    }

    #[test]
    fn exec_attempt_invocation_rewrites_only_the_outcome() {
        let stashed = Invocation {
            command: "local client".into(),
            flags: vec!["port".into()],
            positionals: vec!["name".into()],
            outcome: None,
            suggestion: None,
            #[cfg(unix)]
            local_failure: None,
        };
        let inv = exec_attempt_invocation(&stashed);
        assert_eq!(inv.outcome, Some(Outcome::ExecAttempt));
        assert_eq!(inv.command, "local client");
        assert_eq!(inv.flags, ["port"]);
        assert_eq!(inv.positionals, ["name"]);
        assert_eq!(inv.suggestion, None);
    }

    #[test]
    fn exec_attempt_outcome_sends_the_expected_payload() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("telemetry.json");
        save_state_to(&path, false).unwrap();
        let inv = exec_attempt_invocation(&Invocation {
            command: "local client".into(),
            flags: vec!["query".into()],
            positionals: vec![],
            outcome: None,
            suggestion: None,
            #[cfg(unix)]
            local_failure: None,
        });
        let Action::Send(json) = decide(&path, &inv, 0, &env_of(&[]), None) else {
            panic!("expected Send");
        };
        let value: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(value["command"], "local client");
        assert_eq!(value["flags"], serde_json::json!(["query"]));
        assert_eq!(value["outcome"], "exec_attempt");
        assert_eq!(value["exit_code"], 0);
    }

    #[test]
    fn exec_attempt_is_never_rewritten_to_a_dispatched_outcome() {
        let inv = exec_attempt_invocation(&invocation());
        for exit_code in [0, 1, 3, 4, 23] {
            assert_eq!(decided_outcome(&inv, exit_code), "exec_attempt");
        }
    }

    fn capture_from(args: &[&str]) -> Invocation {
        let mut cmd = crate::cli::Cli::command();
        let matches = cmd.try_get_matches_from_mut(args).unwrap();
        capture(&cmd, &matches)
    }

    #[test]
    fn primary_json_file_aliases_capture_only_canonical_argument_names() {
        for (command, aliases) in [
            (
                vec!["backup", "bucket", "create"],
                vec!["file", "config-file", "config"],
            ),
            (
                vec![
                    "clickhouse",
                    "settings",
                    "set",
                    "--clickhouse",
                    "SECRET-SERVICE",
                ],
                vec!["file", "settings-file"],
            ),
        ] {
            let flags = if command[0] == "backup" {
                vec!["file"]
            } else {
                vec!["clickhouse", "file"]
            };
            for alias in aliases {
                let flag = format!("--{alias}");
                let mut args = vec!["chctl", "cloud"];
                args.extend(command.iter().copied());
                args.extend([flag.as_str(), "SECRET-PATH.json"]);
                let inv = capture_from(&args);
                assert_eq!(inv.flags, flags);
                assert!(inv.positionals.is_empty());
                let json =
                    serde_json::to_string(&build_payload(&inv, 0, &env_of(&[]), None)).unwrap();
                assert!(!json.contains("SECRET"), "file value leaked: {json}");

                args.extend(["--file", "SECRET-OTHER.json"]);
                let lossy = capture_lossy_from(&args);
                assert_eq!(lossy.flags, flags);
                assert_eq!(lossy.outcome, Some(Outcome::OtherParseError));
                let json =
                    serde_json::to_string(&build_payload(&lossy, 2, &env_of(&[]), None)).unwrap();
                assert!(
                    !json.contains("SECRET"),
                    "conflicting file value leaked: {json}"
                );
            }
        }
    }

    #[test]
    fn cloud_resource_selectors_capture_names_only() {
        for (tail, flags) in [
            (
                vec![
                    "--org",
                    "SECRET-ORG",
                    "clickhouse",
                    "update",
                    "--clickhouse",
                    "SECRET-TARGET",
                    "--new-name",
                    "SECRET-REPLACEMENT",
                ],
                vec!["clickhouse", "new-name", "org"],
            ),
            (
                vec!["member", "get", "--email", "SECRET-EMAIL"],
                vec!["email"],
            ),
            (
                vec![
                    "postgres",
                    "restore",
                    "--postgres",
                    "SECRET-SOURCE",
                    "--name",
                    "SECRET-NEW",
                    "--restore-target",
                    "2026-09-01T12:00:00Z",
                ],
                vec!["name", "postgres", "restore-target"],
            ),
        ] {
            let mut args = vec!["chctl", "cloud"];
            args.extend(tail);
            let inv = capture_from(&args);
            assert_eq!(inv.flags, flags);
            let json = serde_json::to_string(&build_payload(&inv, 0, &env_of(&[]), None)).unwrap();
            assert!(!json.contains("SECRET"), "selector value leaked: {json}");
        }
    }

    #[test]
    fn capture_reports_names_only_never_values_or_positionals() {
        for position in [3, 4, 5, 7] {
            let mut args = vec![
                "clickhousectl",
                "cloud",
                "--json",
                "clickhouse",
                "get",
                "--clickhouse",
                "SECRET-SERVICE-ID",
            ];
            args.splice(position..position, ["--org", "SECRET-ORG"]);
            let inv = capture_from(&args);
            assert_eq!(inv.command, "cloud clickhouse get");
            assert_eq!(inv.flags, ["clickhouse", "json", "org"]);
            assert!(inv.positionals.is_empty());
            let json = serde_json::to_string(&build_payload(&inv, 0, &env_of(&[]), None)).unwrap();
            assert!(!json.contains("SECRET"), "payload leaked a value: {json}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn capture_distinguishes_bare_named_and_flag_named_stop() {
        let bare = capture_from(&["clickhousectl", "local", "server", "stop"]);
        assert_eq!(bare.command, "local clickhouse stop");
        assert!(bare.flags.is_empty());
        assert!(
            bare.positionals.is_empty(),
            "an omitted positional must stay absent: {:?}",
            bare.positionals
        );

        let named = capture_from(&["clickhousectl", "local", "server", "stop", "SECRET-NAME"]);
        assert_eq!(named.command, "local clickhouse stop");
        assert!(named.flags.is_empty());
        assert_eq!(named.positionals, ["name"]);

        let flagged = capture_from(&[
            "clickhousectl",
            "local",
            "server",
            "stop",
            "--name",
            "SECRET-NAME",
        ]);
        assert_eq!(flagged.command, "local clickhouse stop");
        assert_eq!(flagged.flags, ["name"]);
        assert!(flagged.positionals.is_empty());

        for inv in [&bare, &named, &flagged] {
            let json = serde_json::to_string(&build_payload(inv, 0, &env_of(&[]), None)).unwrap();
            assert!(!json.contains("SECRET"), "payload leaked a value: {json}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn capture_records_supplied_version_positional() {
        for command in [
            ["clickhousectl", "local", "use", "25.12.9.61"],
            ["clickhousectl", "local", "remove", "25.12.9.61"],
        ] {
            let inv = capture_from(&command);
            assert_eq!(inv.positionals, ["version"], "for {command:?}");
            assert_eq!(
                inv.outcome, None,
                "a successful parse leaves the outcome to dispatch"
            );
        }
    }

    #[cfg(unix)]
    #[test]
    fn capture_excludes_passthrough_positionals() {
        let inv = capture_from(&[
            "clickhousectl",
            "local",
            "client",
            "--",
            "--secret-passthrough-flag",
            "SECRET-VALUE",
        ]);
        assert_eq!(inv.command, "local client");
        assert!(
            inv.positionals.is_empty(),
            "passthrough args were recorded: {:?}",
            inv.positionals
        );

        let inv = capture_from(&[
            "clickhousectl",
            "local",
            "server",
            "start",
            "SECRET-NAME",
            "--",
            "--logger.level=SECRET-LEVEL",
        ]);
        assert_eq!(inv.command, "local clickhouse start");
        assert_eq!(inv.positionals, ["name"]);

        let inv = capture_from(&[
            "clickhousectl",
            "local",
            "postgres",
            "client",
            "--",
            "-c",
            "SECRET-SQL",
        ]);
        assert_eq!(inv.command, "local postgres client");
        assert!(inv.positionals.is_empty());
    }

    #[test]
    fn positional_ids_are_closed_definition_identifiers() {
        fn walk(cmd: &clap::Command, recorded: &mut Vec<String>, passthrough: &mut Vec<String>) {
            for arg in cmd.get_positionals() {
                if is_passthrough_positional(arg) {
                    passthrough.push(arg.get_id().to_string());
                } else {
                    recorded.push(arg.get_id().to_string());
                }
            }
            for sub in cmd.get_subcommands() {
                walk(sub, recorded, passthrough);
            }
        }
        let mut cmd = crate::cli::Cli::command();
        cmd.build();
        let (mut recorded, mut passthrough) = (Vec::new(), Vec::new());
        walk(&cmd, &mut recorded, &mut passthrough);

        assert!(!recorded.is_empty(), "the tree must have positionals");
        for id in &recorded {
            assert!(
                id.chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_'),
                "positional id {id} is not a Rust identifier, so it is not \
                 definition-owned"
            );
        }
        // Forwarding `args` and `feedback`'s trailing free-text `message` share the passthrough markers.
        assert!(
            passthrough.iter().all(|id| id == "args" || id == "message"),
            "unexpected passthrough slots: {passthrough:?}"
        );
        assert!(
            !recorded.contains(&"args".to_string()),
            "a forwarding slot is being recorded: {recorded:?}"
        );
    }

    #[test]
    fn capture_dedupes_propagated_global_flags() {
        let inv = capture_from(&["clickhousectl", "cloud", "--json", "clickhouse", "list"]);
        assert_eq!(inv.command, "cloud clickhouse list");
        assert_eq!(inv.flags, ["json"]);
    }

    #[test]
    fn capture_excludes_default_valued_args() {
        use clap::{Arg, ArgAction, Command};
        let mut cmd = Command::new("root").subcommand(
            Command::new("sub")
                .arg(Arg::new("level").long("level").default_value("info"))
                .arg(
                    Arg::new("verbose")
                        .long("verbose")
                        .action(ArgAction::SetTrue),
                )
                .arg(Arg::new("target")),
        );
        let matches = cmd
            .try_get_matches_from_mut(["root", "sub", "--verbose", "user-data"])
            .unwrap();
        let inv = capture(&cmd, &matches);
        assert_eq!(inv.command, "sub");
        assert_eq!(inv.flags, ["verbose"]);
        assert_eq!(inv.positionals, ["target"]);
    }

    #[test]
    fn capture_excludes_defaulted_positionals() {
        use clap::{Arg, Command};
        let mut cmd = Command::new("root").subcommand(
            Command::new("sub")
                .arg(Arg::new("target").default_value("default"))
                .arg(Arg::new("other")),
        );
        let matches = cmd.try_get_matches_from_mut(["root", "sub"]).unwrap();
        let inv = capture(&cmd, &matches);
        assert!(
            inv.positionals.is_empty(),
            "a defaulted positional was reported as user-supplied: {:?}",
            inv.positionals
        );
    }

    #[test]
    fn capture_with_no_flags_is_empty() {
        #[cfg(unix)]
        let (argv, expected) = (&["clickhousectl", "local", "list"][..], "local list");
        #[cfg(not(unix))]
        let (argv, expected) = (
            &["clickhousectl", "cloud", "clickhouse", "list"][..],
            "cloud clickhouse list",
        );
        let inv = capture_from(argv);
        assert_eq!(inv.command, expected);
        assert!(inv.flags.is_empty());
        assert!(inv.positionals.is_empty());
    }

    fn capture_lossy_from(args: &[&str]) -> Invocation {
        capture_lossy_with(crate::cli::Cli::command(), args)
    }

    fn capture_lossy_with(mut cmd: clap::Command, args: &[&str]) -> Invocation {
        let argv: Vec<std::ffi::OsString> = args.iter().map(Into::into).collect();
        let error = cmd
            .try_get_matches_from_mut(&argv)
            .expect_err("argv must fail to parse for capture_lossy tests");
        capture_lossy(&mut cmd, &argv, &error)
    }

    #[test]
    fn lossy_bare_invocation_is_missing_subcommand() {
        let inv = capture_lossy_from(&["clickhousectl"]);
        assert_eq!(inv.command, "");
        assert!(inv.flags.is_empty());
        assert_eq!(inv.outcome, Some(Outcome::MissingSubcommand));
        assert_eq!(inv.suggestion, None);
    }

    #[test]
    fn lossy_root_help_records_the_help_flag() {
        let inv = capture_lossy_from(&["clickhousectl", "--help"]);
        assert_eq!(inv.command, "");
        assert_eq!(inv.flags, ["help"]);
        assert_eq!(inv.outcome, Some(Outcome::Help));
    }

    #[test]
    fn lossy_nested_help_keeps_the_command_path() {
        let inv = capture_lossy_from(&["clickhousectl", "cloud", "clickhouse", "--help"]);
        assert_eq!(inv.command, "cloud clickhouse");
        assert_eq!(inv.flags, ["help"]);
        assert_eq!(inv.outcome, Some(Outcome::Help));
    }

    #[test]
    fn lossy_short_help_and_version_record_long_names() {
        #[cfg(unix)]
        let (argv, expected) = (&["clickhousectl", "local", "-h"][..], "local");
        #[cfg(not(unix))]
        let (argv, expected) = (&["clickhousectl", "cloud", "-h"][..], "cloud");
        let inv = capture_lossy_from(argv);
        assert_eq!(inv.command, expected);
        assert_eq!(inv.flags, ["help"]);
        assert_eq!(inv.outcome, Some(Outcome::Help));

        let inv = capture_lossy_from(&["clickhousectl", "-V"]);
        assert_eq!(inv.command, "");
        assert_eq!(inv.flags, ["version"]);
        assert_eq!(inv.outcome, Some(Outcome::Version));
    }

    #[test]
    fn lossy_typoed_subcommand_stops_and_carries_the_suggestion() {
        let inv = capture_lossy_from(&["clickhousectl", "cloud", "servce", "list"]);
        assert_eq!(inv.command, "cloud");
        assert!(inv.flags.is_empty());
        assert_eq!(inv.outcome, Some(Outcome::InvalidSubcommand));
        // Clap suggests the hidden `service` alias, which resolves to canonical `clickhouse`.
        assert_eq!(
            inv.suggestion.as_ref().map(DefName::as_str),
            Some("clickhouse")
        );
        let json = serde_json::to_string(&build_payload(&inv, 2, &env_of(&[]), None)).unwrap();
        assert!(!json.contains("servce"), "typo leaked into payload: {json}");
    }

    #[test]
    fn lossy_suggestion_picks_the_most_similar_candidate() {
        use clap::Command;
        use clap::error::{ContextKind, ContextValue};
        // Clap returns multiple suggestions sorted ascending by similarity
        // ("stash" before "start" for "starz"); verify that ordering first.
        let mut cmd = Command::new("root")
            .subcommand(Command::new("stash"))
            .subcommand(Command::new("start"));
        let argv: Vec<std::ffi::OsString> = ["root", "starz"].iter().map(Into::into).collect();
        let error = cmd.try_get_matches_from_mut(&argv).unwrap_err();
        assert_eq!(
            error.get(ContextKind::SuggestedSubcommand),
            Some(&ContextValue::Strings(vec!["stash".into(), "start".into()]))
        );
        let inv = capture_lossy(&mut cmd, &argv, &error);
        assert_eq!(inv.suggestion.as_ref().map(DefName::as_str), Some("start"));
    }

    #[test]
    fn lossy_flag_suggestion_records_the_bare_definition_name() {
        let inv = capture_lossy_from(&["clickhousectl", "cloud", "clickhouse", "list", "--jsn"]);
        assert_eq!(inv.outcome, Some(Outcome::UnknownArgument));
        assert_eq!(inv.suggestion.as_ref().map(DefName::as_str), Some("json"));
    }

    #[test]
    fn suggestion_matching_no_definition_is_dropped() {
        use clap::error::{ContextKind, ContextValue, ErrorKind};
        let mut cmd = crate::cli::Cli::command();
        cmd.build();
        let mut error = clap::Error::new(ErrorKind::InvalidSubcommand);
        error.insert(
            ContextKind::SuggestedSubcommand,
            ContextValue::Strings(vec!["not-a-defined-name".into()]),
        );
        assert_eq!(suggestion_for_error(&cmd, &error), None);

        let mut error = clap::Error::new(ErrorKind::InvalidSubcommand);
        error.insert(
            ContextKind::SuggestedSubcommand,
            ContextValue::Strings(vec!["clickhouse".into(), "not-a-defined-name".into()]),
        );
        assert_eq!(
            suggestion_for_error(&cmd, &error)
                .as_ref()
                .map(DefName::as_str),
            Some("clickhouse")
        );
    }

    #[test]
    fn lossy_unknown_flag_stops_the_walk() {
        #[cfg(unix)]
        let (argv, expected) = (
            &["clickhousectl", "local", "--frobnicate", "list"][..],
            "local",
        );
        #[cfg(not(unix))]
        let (argv, expected) = (
            &["clickhousectl", "cloud", "--frobnicate", "clickhouse"][..],
            "cloud",
        );
        let inv = capture_lossy_from(argv);
        assert_eq!(inv.command, expected);
        assert!(inv.flags.is_empty());
        assert_eq!(inv.outcome, Some(Outcome::UnknownArgument));
        let json = serde_json::to_string(&build_payload(&inv, 2, &env_of(&[]), None)).unwrap();
        assert!(!json.contains("frobnicate"), "unknown flag leaked: {json}");
    }

    #[test]
    fn lossy_required_positional_allows_later_flags() {
        use clap::{Arg, Command, value_parser};
        let cmd = Command::new("root").subcommand(
            Command::new("run")
                .arg(Arg::new("target").required(true))
                .arg(
                    Arg::new("count")
                        .long("count")
                        .value_parser(value_parser!(u16)),
                ),
        );
        let inv = capture_lossy_with(
            cmd,
            &["root", "run", "SECRET-TARGET", "--count", "SECRET-COUNT"],
        );
        assert_eq!(inv.command, "run");
        assert_eq!(inv.flags, ["count"]);
        assert_eq!(inv.outcome, Some(Outcome::InvalidValue));
        let json = serde_json::to_string(&build_payload(&inv, 2, &env_of(&[]), None)).unwrap();
        assert!(
            !json.contains("SECRET"),
            "positional or flag value leaked: {json}"
        );
    }

    #[test]
    fn lossy_optional_positional_allows_later_flags() {
        use clap::{Arg, Command, value_parser};
        let cmd = Command::new("root").subcommand(
            Command::new("run").arg(Arg::new("target")).arg(
                Arg::new("count")
                    .long("count")
                    .value_parser(value_parser!(u16)),
            ),
        );
        let inv = capture_lossy_with(
            cmd,
            &["root", "run", "SECRET-TARGET", "--count", "SECRET-COUNT"],
        );
        assert_eq!(inv.command, "run");
        assert_eq!(inv.flags, ["count"]);
        assert_eq!(inv.outcome, Some(Outcome::InvalidValue));
    }

    #[test]
    fn lossy_variadic_positional_allows_later_flags() {
        use clap::{Arg, Command, value_parser};
        let cmd = Command::new("root").subcommand(
            Command::new("run")
                .arg(Arg::new("targets").num_args(1..))
                .arg(
                    Arg::new("count")
                        .long("count")
                        .value_parser(value_parser!(u16)),
                ),
        );
        let inv = capture_lossy_with(
            cmd,
            &[
                "root",
                "run",
                "SECRET-ONE",
                "SECRET-TWO",
                "--count",
                "SECRET-COUNT",
            ],
        );
        assert_eq!(inv.command, "run");
        assert_eq!(inv.flags, ["count"]);
        assert_eq!(inv.outcome, Some(Outcome::InvalidValue));
    }

    #[test]
    fn lossy_positional_values_can_resemble_flags_and_subcommands() {
        use clap::{Arg, ArgAction, Command};
        let cmd = Command::new("root").subcommand(
            Command::new("run")
                .arg(Arg::new("values").num_args(1..=3).allow_hyphen_values(true))
                .arg(
                    Arg::new("verbose")
                        .long("verbose")
                        .action(ArgAction::SetTrue),
                )
                .subcommand(Command::new("child")),
        );
        let inv = capture_lossy_with(
            cmd,
            &[
                "root",
                "run",
                "SECRET-FIRST",
                "--verbose",
                "child",
                "SECRET-UNMATCHED",
            ],
        );
        assert_eq!(inv.command, "run");
        assert!(inv.flags.is_empty());
        let json = serde_json::to_string(&build_payload(&inv, 2, &env_of(&[]), None)).unwrap();
        assert!(!json.contains("SECRET"), "positional value leaked: {json}");
    }

    #[test]
    fn lossy_flag_like_value_is_not_recorded_as_a_flag() {
        use clap::{Arg, ArgAction, Command, value_parser};
        let cmd = Command::new("root").subcommand(
            Command::new("run")
                .arg(Arg::new("label").long("label").allow_hyphen_values(true))
                .arg(
                    Arg::new("verbose")
                        .long("verbose")
                        .action(ArgAction::SetTrue),
                )
                .arg(
                    Arg::new("count")
                        .long("count")
                        .value_parser(value_parser!(u16)),
                ),
        );
        let inv = capture_lossy_with(
            cmd,
            &[
                "root",
                "run",
                "--label",
                "--verbose",
                "--count",
                "SECRET-COUNT",
            ],
        );
        assert_eq!(inv.command, "run");
        assert_eq!(inv.flags, ["count", "label"]);
    }

    #[test]
    fn lossy_unknown_token_after_positional_still_stops_capture() {
        use clap::{Arg, ArgAction, Command};
        let cmd = Command::new("root").subcommand(
            Command::new("run")
                .arg(Arg::new("target").required(true))
                .arg(Arg::new("known").long("known").action(ArgAction::SetTrue)),
        );
        let inv = capture_lossy_with(
            cmd,
            &[
                "root",
                "run",
                "SECRET-TARGET",
                "SECRET-UNMATCHED",
                "--known",
            ],
        );
        assert_eq!(inv.command, "run");
        assert!(inv.flags.is_empty());
        let json = serde_json::to_string(&build_payload(&inv, 2, &env_of(&[]), None)).unwrap();
        assert!(!json.contains("SECRET"), "unmatched token leaked: {json}");
    }

    #[test]
    fn lossy_flag_value_equal_to_a_subcommand_name_is_skipped() {
        let inv = capture_lossy_from(&[
            "clickhousectl",
            "cloud",
            "clickhouse",
            "delete",
            "--org",
            "list",
        ]);
        assert_eq!(inv.command, "cloud clickhouse delete");
        assert_eq!(inv.flags, ["org"]);
        assert_eq!(inv.outcome, Some(Outcome::MissingRequired));
    }

    #[test]
    fn lossy_inline_flag_value_is_discarded() {
        let inv = capture_lossy_from(&[
            "clickhousectl",
            "cloud",
            "clickhouse",
            "list",
            "--org=SECRET-ORG",
            "junk-token",
        ]);
        assert_eq!(inv.command, "cloud clickhouse list");
        assert_eq!(inv.flags, ["org"]);
        let json = serde_json::to_string(&build_payload(&inv, 2, &env_of(&[]), None)).unwrap();
        assert!(!json.contains("SECRET"), "inline value leaked: {json}");
    }

    #[cfg(unix)]
    #[test]
    fn command_aliases_record_the_canonical_command_path() {
        for (spellings, rest, canonical) in [
            (
                &["clickhouse", "ch", "server"][..],
                &["stop", "dev"][..],
                "local clickhouse stop",
            ),
            (
                &["postgres", "pg"][..],
                &["stop", "dev"][..],
                "local postgres stop",
            ),
        ] {
            for spelling in spellings {
                let argv: Vec<&str> = ["clickhousectl", "local", spelling]
                    .into_iter()
                    .chain(rest.iter().copied())
                    .collect();
                assert_eq!(capture_from(&argv).command, canonical, "{argv:?}");

                let mut failing = argv.clone();
                failing.push("--no-such-flag");
                let lossy = capture_lossy_from(&failing);
                assert_eq!(lossy.command, canonical, "{failing:?}");
            }
        }
    }

    #[test]
    fn cloud_command_aliases_record_the_canonical_command_path() {
        for (spellings, rest, canonical) in [
            (
                &["clickhouse", "ch", "service"][..],
                &["get", "--clickhouse", "svc-1"][..],
                "cloud clickhouse get",
            ),
            (
                &["postgres", "pg"][..],
                &["get", "--postgres", "pg-1"][..],
                "cloud postgres get",
            ),
        ] {
            for spelling in spellings {
                let argv: Vec<&str> = ["clickhousectl", "cloud", spelling]
                    .into_iter()
                    .chain(rest.iter().copied())
                    .collect();
                assert_eq!(capture_from(&argv).command, canonical, "{argv:?}");

                let mut failing = argv.clone();
                failing.push("--no-such-flag");
                let lossy = capture_lossy_from(&failing);
                assert_eq!(lossy.command, canonical, "{failing:?}");
            }
        }
    }

    #[cfg(unix)]
    #[test]
    fn lossy_long_aliases_record_the_canonical_names() {
        let inv = capture_lossy_from(&[
            "clickhousectl",
            "local",
            "server",
            "start",
            "--fg",
            "--config-file",
            "SECRET-CONFIG",
            "--http-port",
            "SECRET-PORT",
        ]);
        assert_eq!(inv.command, "local clickhouse start");
        assert_eq!(inv.flags, ["config", "foreground", "http-port"]);
        assert_eq!(inv.outcome, Some(Outcome::InvalidValue));
        let json = serde_json::to_string(&build_payload(&inv, 2, &env_of(&[]), None)).unwrap();
        assert!(!json.contains("SECRET"), "flag value leaked: {json}");
    }

    #[cfg(unix)]
    #[test]
    fn lossy_short_flag_value_equal_to_a_subcommand_name_is_skipped() {
        let inv = capture_lossy_from(&[
            "clickhousectl",
            "local",
            "client",
            "-q",
            "list",
            "-p",
            "SECRET-NOT-A-PORT",
        ]);
        assert_eq!(inv.command, "local client");
        assert_eq!(inv.flags, ["port", "query"]);
        assert_eq!(inv.outcome, Some(Outcome::InvalidValue));
        let json = serde_json::to_string(&build_payload(&inv, 2, &env_of(&[]), None)).unwrap();
        assert!(!json.contains("SECRET"), "flag value leaked: {json}");
    }

    #[test]
    fn lossy_short_cluster_resolves_each_char_and_discards_attached_value() {
        use clap::{Arg, ArgAction, Command};
        let mut cmd = Command::new("root").subcommand(
            Command::new("sub")
                .arg(
                    Arg::new("verbose")
                        .long("verbose")
                        .short('v')
                        .action(ArgAction::SetTrue),
                )
                .arg(Arg::new("quiet").short('q').action(ArgAction::SetTrue))
                .arg(Arg::new("level").long("level").short('l').short_alias('L')),
        );
        let argv: Vec<std::ffi::OsString> = ["root", "sub", "-qvLSECRET-LEVEL", "junk-token"]
            .iter()
            .map(Into::into)
            .collect();
        let error = cmd.try_get_matches_from_mut(&argv).unwrap_err();
        let inv = capture_lossy(&mut cmd, &argv, &error);
        assert_eq!(inv.command, "sub");
        assert_eq!(inv.flags, ["level", "quiet", "verbose"]);
        let json = serde_json::to_string(&build_payload(&inv, 2, &env_of(&[]), None)).unwrap();
        assert!(!json.contains("SECRET"), "attached value leaked: {json}");
    }

    #[test]
    fn lossy_unknown_short_stops_the_walk() {
        let inv = capture_lossy_from(&[
            "clickhousectl",
            "cloud",
            "clickhouse",
            "list",
            "-Z",
            "--org",
            "SECRET-ORG",
        ]);
        assert_eq!(inv.command, "cloud clickhouse list");
        assert!(inv.flags.is_empty());
        assert_eq!(inv.outcome, Some(Outcome::UnknownArgument));
        let json = serde_json::to_string(&build_payload(&inv, 2, &env_of(&[]), None)).unwrap();
        assert!(!json.contains("SECRET"), "post-break token leaked: {json}");

        use clap::{Arg, ArgAction, Command};
        let mut cmd = Command::new("root").subcommand(
            Command::new("sub").arg(
                Arg::new("verbose")
                    .long("verbose")
                    .short('v')
                    .action(ArgAction::SetTrue),
            ),
        );
        let argv: Vec<std::ffi::OsString> = ["root", "sub", "-vZ"].iter().map(Into::into).collect();
        let error = cmd.try_get_matches_from_mut(&argv).unwrap_err();
        let inv = capture_lossy(&mut cmd, &argv, &error);
        assert_eq!(inv.command, "sub");
        assert_eq!(inv.flags, ["verbose"]);
    }

    #[test]
    fn lossy_double_dash_stops_the_walk() {
        #[cfg(unix)]
        let (argv, expected) = (
            &["clickhousectl", "local", "--", "SECRET-POSITIONAL"][..],
            "local",
        );
        #[cfg(not(unix))]
        let (argv, expected) = (
            &["clickhousectl", "cloud", "--", "SECRET-POSITIONAL"][..],
            "cloud",
        );
        let inv = capture_lossy_from(argv);
        assert_eq!(inv.command, expected);
        assert!(inv.flags.is_empty());
        let json = serde_json::to_string(&build_payload(&inv, 2, &env_of(&[]), None)).unwrap();
        assert!(!json.contains("SECRET"), "post-`--` token leaked: {json}");
    }

    #[test]
    fn lossy_double_dash_after_positional_stops_the_walk() {
        use clap::{Arg, ArgAction, Command};
        let cmd = Command::new("root").subcommand(
            Command::new("run")
                .arg(Arg::new("target").required(true))
                .arg(Arg::new("known").long("known").action(ArgAction::SetTrue)),
        );
        let inv = capture_lossy_with(cmd, &["root", "run", "SECRET-TARGET", "--", "--known"]);
        assert_eq!(inv.command, "run");
        assert!(inv.flags.is_empty());
    }

    #[test]
    fn lossy_hostile_argv_never_reaches_the_payload() {
        let inv = capture_lossy_from(&[
            "clickhousectl",
            "cloud",
            "--json",
            "clickhouse",
            "get",
            "--clickhouse",
            "SECRET-SERVICE-ID",
            "--org",
            "SECRET-ORG",
            "--wat",
            "SECRET-TRAILING",
        ]);
        assert_eq!(inv.command, "cloud clickhouse get");
        assert_eq!(inv.outcome, Some(Outcome::UnknownArgument));
        // The walk consumed both selector values and stopped only at `--wat`.
        assert_eq!(inv.flags, ["clickhouse", "json", "org"]);
        let json = serde_json::to_string(&build_payload(&inv, 2, &env_of(&[]), None)).unwrap();
        assert!(!json.contains("SECRET"), "payload leaked a value: {json}");
    }

    #[cfg(unix)]
    #[test]
    fn lossy_missing_required_positional_is_absent() {
        for args in [
            &["clickhousectl", "local", "use"],
            &["clickhousectl", "local", "remove"],
        ] {
            let inv = capture_lossy_from(args);
            assert_eq!(inv.outcome, Some(Outcome::MissingRequired), "for {args:?}");
            assert!(
                inv.positionals.is_empty(),
                "a missing positional was recorded for {args:?}: {:?}",
                inv.positionals
            );
        }
    }

    #[cfg(unix)]
    #[test]
    fn lossy_supplied_positional_records_the_slot_id() {
        let inv = capture_lossy_from(&[
            "clickhousectl",
            "local",
            "remove",
            "SECRET-VERSION",
            "--frobnicate",
        ]);
        assert_eq!(inv.command, "local remove");
        assert_eq!(inv.outcome, Some(Outcome::UnknownArgument));
        assert_eq!(inv.positionals, ["version"]);
        let json = serde_json::to_string(&build_payload(&inv, 2, &env_of(&[]), None)).unwrap();
        assert!(!json.contains("SECRET"), "positional value leaked: {json}");
    }

    #[test]
    fn lossy_tokens_after_double_dash_are_not_positionals() {
        #[cfg(unix)]
        let (argv, expected) = (
            &["clickhousectl", "local", "--", "SECRET-ONE", "SECRET-TWO"][..],
            "local",
        );
        #[cfg(not(unix))]
        let (argv, expected) = (
            &["clickhousectl", "cloud", "--", "SECRET-ONE", "SECRET-TWO"][..],
            "cloud",
        );
        let inv = capture_lossy_from(argv);
        assert_eq!(inv.command, expected);
        assert!(inv.positionals.is_empty());
        let json = serde_json::to_string(&build_payload(&inv, 2, &env_of(&[]), None)).unwrap();
        assert!(!json.contains("SECRET"), "post-`--` token leaked: {json}");
    }

    #[test]
    fn lossy_passthrough_positionals_are_excluded() {
        use clap::{Arg, Command, value_parser};
        let cmd = Command::new("root").subcommand(
            Command::new("run")
                .arg(Arg::new("target"))
                .arg(
                    Arg::new("args")
                        .num_args(0..)
                        .trailing_var_arg(true)
                        .allow_hyphen_values(true),
                )
                .arg(
                    Arg::new("count")
                        .long("count")
                        .value_parser(value_parser!(u16)),
                ),
        );
        let inv = capture_lossy_with(
            cmd,
            &[
                "root",
                "run",
                "--count",
                "SECRET-COUNT",
                "SECRET-TARGET",
                "--secret-forwarded",
                "SECRET-FORWARDED-VALUE",
            ],
        );
        assert_eq!(inv.command, "run");
        assert_eq!(inv.flags, ["count"]);
        assert_eq!(
            inv.positionals,
            ["target"],
            "only the CLI's own slot may be recorded"
        );
        let json = serde_json::to_string(&build_payload(&inv, 2, &env_of(&[]), None)).unwrap();
        assert!(!json.contains("SECRET"), "forwarded argv leaked: {json}");
    }

    #[test]
    fn lossy_value_terminator_records_no_positional() {
        use clap::{Arg, Command};
        let cmd = Command::new("root").subcommand(
            Command::new("run")
                .arg(Arg::new("values").num_args(1..).value_terminator(";"))
                .arg(Arg::new("after")),
        );
        let inv = capture_lossy_with(cmd, &["root", "run", ";", "SECRET-JUNK", "SECRET-EXTRA"]);
        assert_eq!(inv.command, "run");
        assert_eq!(inv.positionals, ["after"]);
        let json = serde_json::to_string(&build_payload(&inv, 2, &env_of(&[]), None)).unwrap();
        assert!(!json.contains("SECRET"), "terminated value leaked: {json}");
    }

    #[test]
    fn hostile_positional_fixtures_never_reach_the_payload() {
        const HOSTILE: &[&str] = &[
            "AKIAIOSFODNN7EXAMPLE",
            "sk-live-0123456789abcdef",
            "postgres://user:pa55w0rd@db.internal:5432/prod",
            "s3://bucket/customer-export.csv",
            "/Users/someone/.ssh/id_rsa",
            "ghp_0123456789abcdefghijklmnopqrstuvwxyz",
        ];
        for hostile in HOSTILE {
            let inv = capture_from(&[
                "clickhousectl",
                "cloud",
                "clickhouse",
                "get",
                "--clickhouse",
                hostile,
            ]);
            assert!(inv.positionals.is_empty());
            let json = serde_json::to_string(&build_payload(&inv, 0, &env_of(&[]), None)).unwrap();
            assert!(!json.contains(hostile), "leaked {hostile}: {json}");

            let inv = capture_lossy_from(&[
                "clickhousectl",
                "cloud",
                "clickhouse",
                "get",
                "--clickhouse",
                hostile,
                "--frobnicate",
            ]);
            assert!(inv.positionals.is_empty());
            let json = serde_json::to_string(&build_payload(&inv, 2, &env_of(&[]), None)).unwrap();
            assert!(!json.contains(hostile), "leaked {hostile}: {json}");

            let inv = capture_from(&["clickhousectl", "local", "client", "--", hostile]);
            assert!(inv.positionals.is_empty());
            let json = serde_json::to_string(&build_payload(&inv, 0, &env_of(&[]), None)).unwrap();
            assert!(!json.contains(hostile), "leaked {hostile}: {json}");
        }
    }

    #[test]
    fn state_path_is_telemetry_json_under_base_dir() {
        let path = state_path().unwrap();
        assert!(path.ends_with(".clickhouse/telemetry.json"));
    }
}
