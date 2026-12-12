//! The one wait engine for Cloud commands: `--wait`, `--wait-timeout`, and the
//! loop that probes a resource until it reaches a state, within one deadline.
//!
//! # Adding `--wait` to an asynchronous command
//!
//! An async command already describes its completion as a [`NextStep`] (the
//! `next` hint in its JSON output). `--wait` runs that same value, so the hint
//! agents read and the wait the CLI runs cannot drift apart. No per-command
//! classifier is written for a single-field wait.
//!
//! 1. **Flags.** Flatten [`WaitArgs`] into the command's clap variant and say
//!    what `--wait` waits for with `mut_arg` (a missing help fails
//!    `whole_command_tree_has_descriptions`):
//!
//!    ```ignore
//!    #[command(mut_arg("wait", |arg| arg.help("Wait until the service is running")))]
//!    Start {
//!        #[command(flatten)]
//!        service: ClickHouseSelector,
//!        #[command(flatten)]
//!        wait: WaitArgs,
//!    },
//!    ```
//!
//!    `--wait-timeout` without `--wait` is a usage error. A command whose wait
//!    is built in behind another flag (`delete --force`, `udf attach --wake`)
//!    also accepts `--wait-timeout` with that flag: put the flag in the
//!    [`WAIT_TRIGGER`] group and add [`wait_trigger_group`] to the command
//!    (`#[arg(long, group = WAIT_TRIGGER)]` and
//!    `#[command(group(wait_trigger_group()))]`). A command that always waits
//!    and has no `--wait` (`udf deploy`) declares its own `wait_timeout:
//!    Option<u64>` with `help = WAIT_TIMEOUT_HELP` and
//!    `value_parser = wait_timeout_parser()`, and resolves it with
//!    [`WaitTimeout::from_flag`]. When a flag makes the invocation impossible to
//!    follow (no field confirms it), reject `--wait` with clap
//!    `conflicts_with`, or [`CloudError::usage`] before any request is sent.
//! 2. **Permissions.** Add the probe's read to the command's `PERMISSIONS` as
//!    `Conditional::flag("wait", &[&op::<GET>])`.
//! 3. **Handler.** Build a [`Waiter`] once per command
//!    (`let waiter = wait.waiter(json);`), send the request, then pair the
//!    command's `NextStep` with the read its `command` makes:
//!
//!    ```ignore
//!    let completion = Completion::new(
//!        Subject::new("clickhouse", service_id, "start", format!("the start of service {service_id}")),
//!        service_next(&org_id, service_id, ServiceOperation::Start),
//!        || client.get_service(&org_id, service_id),
//!    );
//!    waiter.settle(service, completion).await.print(|service, next| {
//!        if json {
//!            println!("{}", json_with_next(&service, next)?);
//!        } else if next.is_none() {
//!            println!("Service is now {}", or_absent(service.state.as_ref()));
//!        } else {
//!            println!("Service start request accepted");
//!        }
//!        Ok(())
//!    })
//!    ```
//!
//!    [`Waiter::settle`] never fails: it returns a [`Settled`] whose
//!    [`Settled::print`] prints first and then returns the wait's error, so the
//!    accepted object (which may hold a one-time secret) is always printed.
//!    Inside `print`, `next` is `None` exactly when the wait completed. Use
//!    [`Waiter::settle_with`] when the probe's type differs from the accepted
//!    one: `create` puts the polled service into its response, a delete keeps
//!    its response (`|_, _| ()`). Print one-time credentials in human mode, and
//!    write `--dotenv`, before calling either.
//! 4. **Spec shapes.** All are data on the `NextStep`: `until` values (enum
//!    strings, booleans, or the value just requested), `fail_on` values, and
//!    `until_error_code` (a probe failing with that code is done; `until` may be
//!    empty). [`Completion::require_change`] guards against an `until` value
//!    visible before the change starts; [`Completion::accepted_while_failed`]
//!    keeps a failure state the request was accepted in pending until another
//!    value is seen; [`Completion::note`] says that a pending state waits on a
//!    person.
//! 5. **Several phases, one deadline.** Every wait a [`Waiter`] runs shares
//!    [`Waiter::deadline`], started by the first one. A phase that is not a
//!    single field (a composite) calls [`wait_for`] with that deadline, its own
//!    classifier, and [`Waiter::progress`] for its stderr lines.
//! 6. **Tests.** Clap tests beside the definition (`--wait-timeout` without
//!    `--wait` fails); the classifier and `settle` are covered here once, so a
//!    command needs only its `NextStep` unit test and, per command family, one
//!    wiremock test under `tests/cloud/` (`--wait` success and stdout).
//! 7. **Docs.** The command's `CONTEXT FOR AGENTS` line, its user guide, and
//!    the table in `docs/reference/automation.md`.
//!
//! # Probe failures
//!
//! A probe that fails transiently does not end the wait. What a failed probe
//! means is read from [`CloudError::failure`] only, never from message text
//! (#450):
//!
//! - its error code is the spec's `until_error_code`: done;
//! - rate limited (429): keep waiting, sleeping for the response's
//!   `Retry-After` when it has one and backing off otherwise, until the deadline;
//! - transport failure, timeout (including 408/504) or 5xx: keep waiting and
//!   back off, but give up with that probe's error after
//!   [`MAX_TRANSIENT_FAILURES`] in a row, so an outage is reported;
//! - anything else: fail at once with the probe's error.
//!
//! Back-off delays double from the poll interval to [`BACKOFF_CAP`] with
//! jitter, return to the poll interval after a probe that succeeds, and never
//! run past the deadline. A probe gets the time left, but at least
//! [`PROBE_GRACE`], so the check due at the deadline still reads the state; one
//! still running after that is abandoned and the wait times out. The poll interval and the timeout are resolved here
//! from the hidden `crate::timing` overrides, not by each caller.
//!
//! # Progress
//!
//! Always on stderr. Human mode: a header naming the poll command, then one
//! `  state: <STATE>` line per transition. JSON mode: one NDJSON object per
//! line, `{"event":"wait_start",...}` first (resource, ID, operation, timeout
//! and the `next` hint, so a process killed mid-wait has still said how to
//! poll), then `{"event":"wait_state",...}` per transition.

use crate::backoff::Backoff;
use crate::cloud::client::{CloudError, Result as CloudResult};
use crate::cloud::output::{ABSENT, CloudErrorCode, CloudErrorDetail, NextStep};
use crate::failure::{ApiFailure, FailureKind};
use serde::Serialize;
use serde_json::Value;
use std::cell::Cell;
use std::io::IsTerminal;
use std::time::Duration;
use tokio::time::Instant;

/// Gap between probes of a [`wait_for`] phase; a [`Completion`] polls every
/// `NextStep::interval_seconds` instead. `CHCTL_WAIT_POLL_INTERVAL_MS` replaces
/// both under test.
const POLL_INTERVAL: Duration = Duration::from_secs(5);
/// Longest gap between failing probes without a `Retry-After`.
const BACKOFF_CAP: Duration = Duration::from_secs(60);
/// The back-off cap in poll intervals, so a shortened test interval also
/// shortens the cap; at the shipped interval this is [`BACKOFF_CAP`].
const BACKOFF_CAP_INTERVALS: u32 = 12;
/// Fraction of each back-off delay taken off at random, so callers sharing a
/// rate limit stop probing in step.
const BACKOFF_JITTER: f64 = 0.2;
/// Transient probe failures in a row after which the wait reports the last one.
pub(super) const MAX_TRANSIENT_FAILURES: u32 = 5;
/// The least time a status check gets, even at the deadline: the last check,
/// due as the deadline passes, still reads the state instead of being cut off
/// before any response could arrive.
const PROBE_GRACE: Duration = Duration::from_secs(5);

/// The bound of every Cloud wait unless `--wait-timeout` says otherwise.
pub(crate) const DEFAULT_WAIT_TIMEOUT: Duration = Duration::from_secs(600);

/// Clap group of the flags that start a wait; `--wait-timeout` requires one.
/// [`WaitArgs::wait`] is in it; a flag with a built-in wait joins it.
pub(crate) const WAIT_TRIGGER: &str = "wait_trigger";

/// Help for `--wait-timeout`, the same on every Cloud command.
pub(crate) const WAIT_TIMEOUT_HELP: &str =
    "Longest wait in seconds, across every phase (default 600)";

/// The `--wait-timeout` value parser: whole seconds, at least 1.
pub(crate) fn wait_timeout_parser() -> clap::builder::RangedU64ValueParser<u64> {
    clap::value_parser!(u64).range(1..)
}

/// Declares [`WAIT_TRIGGER`] on a command whose own flag also starts a wait,
/// so that flag and `--wait` may be given together.
pub(crate) fn wait_trigger_group() -> clap::ArgGroup {
    clap::ArgGroup::new(WAIT_TRIGGER).multiple(true)
}

/// `--wait` and `--wait-timeout` for a command whose wait is opt-in.
///
/// `--wait` has no help of its own: each command says what it waits for with
/// `#[command(mut_arg("wait", |arg| arg.help("...")))]`.
#[derive(clap::Args, Debug, Clone, Copy, Default, PartialEq, Eq)]
#[group(skip)]
pub(crate) struct WaitArgs {
    #[arg(long, group = WAIT_TRIGGER)]
    pub(crate) wait: bool,

    #[arg(
        long,
        value_name = "SECONDS",
        requires = WAIT_TRIGGER,
        value_parser = wait_timeout_parser(),
        help = WAIT_TIMEOUT_HELP
    )]
    pub(crate) wait_timeout: Option<u64>,
}

impl WaitArgs {
    /// The command's waiter: waits on [`Waiter::settle`] only with `--wait`.
    pub(crate) fn waiter(self, json: bool) -> Waiter {
        Waiter::new(self.wait, WaitTimeout::from_flag(self.wait_timeout), json)
    }
}

/// What a successful probe says about the wait.
pub(super) enum Outcome {
    Done,
    Pending(String),
    Failed(String, CloudErrorCode),
}

/// How long a wait may run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum WaitTimeout {
    /// A bound fixed in code; `CHCTL_WAIT_TIMEOUT_MS` replaces it under test.
    Default(Duration),
    /// A bound the user gave on the command line; used as given.
    Requested(Duration),
}

impl WaitTimeout {
    /// `--wait-timeout`: as given, or [`DEFAULT_WAIT_TIMEOUT`] when absent.
    pub(crate) fn from_flag(seconds: Option<u64>) -> Self {
        match seconds {
            Some(seconds) => Self::Requested(Duration::from_secs(seconds)),
            None => Self::Default(DEFAULT_WAIT_TIMEOUT),
        }
    }

    /// The bound this wait runs to.
    pub(crate) fn resolve(self) -> Duration {
        match self {
            Self::Default(default) => {
                crate::timing::duration_override(crate::timing::WAIT_TIMEOUT_ENV, default)
            }
            Self::Requested(requested) => requested,
        }
    }
}

/// The instant every phase of one command's wait must finish by.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Deadline {
    at: Instant,
    budget: Duration,
}

impl Deadline {
    /// Starts the clock now on `timeout`.
    pub(crate) fn start(timeout: WaitTimeout) -> Self {
        Self::after(timeout.resolve())
    }

    fn after(budget: Duration) -> Self {
        let now = Instant::now();
        Self {
            // A bound too large to add saturates a century out.
            at: now
                .checked_add(budget)
                .unwrap_or_else(|| now + Duration::from_secs(100 * 365 * 24 * 60 * 60)),
            budget,
        }
    }

    fn remaining(&self) -> Duration {
        self.at.saturating_duration_since(Instant::now())
    }
}

/// The wait one command runs, shared by all its phases: whether `--wait` was
/// given, the one deadline, and the output mode for progress.
pub(crate) struct Waiter {
    requested: bool,
    timeout: WaitTimeout,
    json: bool,
    deadline: Cell<Option<Deadline>>,
}

impl Waiter {
    /// `requested` is `--wait`; `timeout` bounds every phase together.
    pub(crate) fn new(requested: bool, timeout: WaitTimeout, json: bool) -> Self {
        Self {
            requested,
            timeout,
            json,
            deadline: Cell::new(None),
        }
    }

    /// Whether `--wait` was given.
    pub(crate) fn requested(&self) -> bool {
        self.requested
    }

    /// The command's one deadline; the first wait to ask starts the clock.
    pub(crate) fn deadline(&self) -> Deadline {
        match self.deadline.get() {
            Some(deadline) => deadline,
            None => {
                let deadline = Deadline::start(self.timeout);
                self.deadline.set(Some(deadline));
                deadline
            }
        }
    }

    /// Starts the stderr progress of a phase with its own classifier.
    pub(crate) fn progress<'a>(&self, subject: &'a Subject, next: &'a NextStep) -> Progress<'a> {
        let verbose =
            !self.json && std::io::stderr().is_terminal() && std::env::var_os("CI").is_none();
        let progress = Progress::new(self.json, verbose, subject, next);
        progress.emit_start(self.deadline().remaining());
        progress
    }

    /// Without `--wait`: `accepted` with its `next`. With `--wait`: the value
    /// the last probe read and no `next` once `completion` is done; on any
    /// failure, `accepted` with `next` and the error.
    pub(crate) async fn settle<T, F, Fut>(
        &self,
        accepted: T,
        completion: Completion<F>,
    ) -> Settled<T>
    where
        T: Serialize,
        F: FnMut() -> Fut,
        Fut: std::future::Future<Output = CloudResult<T>>,
    {
        if !self.requested {
            return Settled::accepted(accepted, completion.next, None);
        }
        let Some(state) = completion.accepted_state(&accepted) else {
            // The accepted response already shows the change finished.
            return Settled::completed(accepted);
        };
        let next = completion.next.clone();
        match self.follow(completion, state).await {
            Ok(Some(polled)) => Settled::completed(polled),
            Ok(None) => Settled::completed(accepted),
            Err(error) => Settled::accepted(accepted, next, Some(error)),
        }
    }

    /// [`Waiter::settle`] for a probe whose type differs from the accepted
    /// value's: `merge` folds the final probe into `accepted`. It is not called
    /// when the probe completed by failing with `until_error_code`, nor when
    /// `accepted` already shows the change finished (read at
    /// [`Completion::accepted_field`]), which then completes with no probe.
    pub(crate) async fn settle_with<A, P, F, Fut>(
        &self,
        mut accepted: A,
        completion: Completion<F>,
        merge: impl FnOnce(&mut A, P),
    ) -> Settled<A>
    where
        A: Serialize,
        P: Serialize,
        F: FnMut() -> Fut,
        Fut: std::future::Future<Output = CloudResult<P>>,
    {
        if !self.requested {
            return Settled::accepted(accepted, completion.next, None);
        }
        let Some(state) = completion.accepted_state(&accepted) else {
            // The accepted response already shows the change finished.
            return Settled::completed(accepted);
        };
        let next = completion.next.clone();
        match self.follow(completion, state).await {
            Ok(polled) => {
                if let Some(polled) = polled {
                    merge(&mut accepted, polled);
                }
                Settled::completed(accepted)
            }
            Err(error) => Settled::accepted(accepted, next, Some(error)),
        }
    }

    /// Waits for `completion` whether or not `--wait` was given: a wait
    /// built into the command. `None` means the probe failed with the spec's
    /// `until_error_code` (the resource is gone).
    #[cfg_attr(not(test), expect(dead_code, reason = "first used by PR 6 (UDFs)"))]
    pub(crate) async fn run<P, F, Fut>(&self, completion: Completion<F>) -> CloudResult<Option<P>>
    where
        P: Serialize,
        F: FnMut() -> Fut,
        Fut: std::future::Future<Output = CloudResult<P>>,
    {
        self.follow(completion, None).await
    }

    /// Probes `completion` under the command's deadline. `accepted` is the
    /// accepted response's value of the field, when it has one.
    async fn follow<P, F, Fut>(
        &self,
        completion: Completion<F>,
        accepted: Option<Value>,
    ) -> CloudResult<Option<P>>
    where
        P: Serialize,
        F: FnMut() -> Fut,
        Fut: std::future::Future<Output = CloudResult<P>>,
    {
        let Completion {
            subject,
            next,
            probe,
            notes,
            require_change,
            accepted_while_failed,
            accepted_field: _,
        } = completion;
        let spec = Spec::of(&next, &notes);
        let guard = Guard::new(require_change, accepted.clone(), &spec)
            .excusing_accepted_failure(accepted_while_failed);
        let mut progress = self.progress(&subject, &next);
        if let Some(accepted) = &accepted {
            progress.state(&state_label(accepted), spec.note(accepted));
        }
        let interval = Duration::from_secs(next.interval_seconds);
        let hint = format!("check it with `{}`", next.command);
        let wait = Wait {
            what: &subject.what,
            deadline: self.deadline(),
            hint: &hint,
            settle_first: true,
        };
        run(
            Pace::resolve(interval),
            wait,
            probe,
            |value: &P| {
                let state = probe_field(value, spec.field)?;
                Ok(spec.classify(&state, &guard))
            },
            |value: &P, _| {
                if let Ok(state) = probe_field(value, spec.field) {
                    progress.state(&state_label(&state), spec.note(&state));
                }
            },
            spec.until_error_code,
            crate::failure::note_retry,
        )
        .await
    }
}

/// The resource a wait follows, for progress and messages.
pub(crate) struct Subject {
    /// Command group, e.g. `clickhouse`, `postgres`, `clickpipe`.
    pub(crate) resource: &'static str,
    pub(crate) id: String,
    /// The command's verb, e.g. `create`, `stop`.
    pub(crate) operation: &'static str,
    /// Names the change waited on, e.g. "the stop of service <ID>".
    pub(crate) what: String,
}

impl Subject {
    pub(crate) fn new(
        resource: &'static str,
        id: impl Into<String>,
        operation: &'static str,
        what: impl Into<String>,
    ) -> Self {
        Self {
            resource,
            id: id.into(),
            operation,
            what: what.into(),
        }
    }
}

/// What `--wait` runs for one accepted change: the command's [`NextStep`] and
/// the read its `command` makes.
pub(crate) struct Completion<F> {
    subject: Subject,
    next: NextStep,
    probe: F,
    notes: Vec<(Value, &'static str)>,
    require_change: bool,
    accepted_while_failed: bool,
    /// Where the accepted response holds the field, when not at `next.field`.
    accepted_field: Option<&'static str>,
}

impl<F> Completion<F> {
    pub(crate) fn new(subject: Subject, next: NextStep, probe: F) -> Self {
        Self {
            subject,
            next,
            probe,
            notes: Vec::new(),
            require_change: false,
            accepted_while_failed: false,
            accepted_field: None,
        }
    }

    /// Where the accepted response holds the field the probe reads at
    /// `next.field` (dot-separated for a nested one), for a
    /// [`Waiter::settle_with`] whose accepted type wraps the probe's:
    /// `clickhouse create` returns the service under `service`.
    pub(crate) fn accepted_field(mut self, field: &'static str) -> Self {
        self.accepted_field = Some(field);
        self
    }

    /// The accepted response's value of the field, or `None` when it already
    /// shows the change finished, so there is nothing to wait for.
    fn accepted_state<A: Serialize>(&self, accepted: &A) -> Option<Option<Value>> {
        let field = self.accepted_field.unwrap_or(self.next.field);
        let state = serde_json::to_value(accepted)
            .ok()
            .and_then(|value| field_value(&value, field))
            .filter(|value| !value.is_null());
        let done = state.as_ref().is_some_and(|state| {
            !self.require_change && Spec::of(&self.next, &self.notes).done(state)
        });
        (!done).then_some(state)
    }

    /// Says, in progress and in a timeout, that pending `state` waits on
    /// someone, e.g. "waiting for the endpoint owner to accept it".
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "first used by PR 5 (ClickPipes)")
    )]
    pub(crate) fn note<T: Serialize>(mut self, state: &T, note: &'static str) -> Self {
        if let Ok(state) = serde_json::to_value(state) {
            self.notes.push((state, note));
        }
        self
    }

    /// An `until` value counts only after a pending value, or a value other
    /// than the accepted response's, has been seen: for a request accepted
    /// while the resource already reads as done (`clickpipe resync` on a
    /// `Running` pipe).
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "first used by PR 5 (ClickPipes)")
    )]
    pub(crate) fn require_change(mut self) -> Self {
        self.require_change = true;
        self
    }

    /// A `fail_on` value equal to the accepted response's is pending, not
    /// failed, until a different value has been seen: for a request accepted
    /// while the resource is already failed (`clickpipe start` on a `Failed`
    /// pipe), whose response still shows the old state.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "first used by PR 5 (ClickPipes)")
    )]
    pub(crate) fn accepted_while_failed(mut self) -> Self {
        self.accepted_while_failed = true;
        self
    }
}

/// The parts of a [`Completion`] the classifier reads.
struct Spec<'a> {
    field: &'static str,
    until: &'a [Value],
    fail_on: &'a [Value],
    until_error_code: Option<CloudErrorCode>,
    notes: &'a [(Value, &'static str)],
}

impl<'a> Spec<'a> {
    fn of(next: &'a NextStep, notes: &'a [(Value, &'static str)]) -> Self {
        Self {
            field: next.field,
            until: &next.until,
            fail_on: &next.fail_on,
            until_error_code: next.until_error_code,
            notes,
        }
    }

    fn done(&self, state: &Value) -> bool {
        self.until.contains(state)
    }

    fn pending(&self, state: &Value) -> bool {
        !self.until.contains(state) && !self.fail_on.contains(state)
    }

    fn note(&self, state: &Value) -> Option<&'static str> {
        self.notes
            .iter()
            .find(|(noted, _)| noted == state)
            .map(|(_, note)| *note)
    }

    /// The one classifier: `until` is done, `fail_on` failed, anything else
    /// (including an absent field) pending.
    fn classify(&self, state: &Value, guard: &Guard) -> Outcome {
        let label = state_label(state);
        if self.fail_on.contains(state) && !guard.excuses(state) {
            return Outcome::Failed(
                format!("{} is {label}", self.field),
                CloudErrorCode::OperationFailed,
            );
        }
        if self.done(state) && guard.admits(state) {
            return Outcome::Done;
        }
        guard.saw(state, self);
        Outcome::Pending(match self.note(state) {
            Some(note) => format!("{label} ({note})"),
            None => label,
        })
    }
}

/// The first-probe race guards of [`Completion::require_change`] and
/// [`Completion::accepted_while_failed`].
struct Guard {
    /// The accepted response's value, when it had one.
    accepted: Option<Value>,
    armed: Cell<bool>,
    /// The accepted value is excused from `fail_on`: set by
    /// [`Completion::accepted_while_failed`], cleared by any other value.
    excused: Cell<bool>,
}

impl Guard {
    fn new(require_change: bool, accepted: Option<Value>, spec: &Spec) -> Self {
        let armed = !require_change || accepted.as_ref().is_some_and(|value| spec.pending(value));
        Self {
            accepted,
            armed: Cell::new(armed),
            excused: Cell::new(false),
        }
    }

    fn excusing_accepted_failure(self, accepted_while_failed: bool) -> Self {
        self.excused
            .set(accepted_while_failed && self.accepted.is_some());
        self
    }

    fn excuses(&self, state: &Value) -> bool {
        self.excused.get() && self.accepted.as_ref() == Some(state)
    }

    fn admits(&self, state: &Value) -> bool {
        self.armed.get()
            || self
                .accepted
                .as_ref()
                .is_some_and(|accepted| accepted != state)
    }

    fn saw(&self, state: &Value, spec: &Spec) {
        if spec.pending(state) {
            self.armed.set(true);
        }
        if self.accepted.as_ref() != Some(state) {
            self.excused.set(false);
        }
    }
}

/// The value of `field` (dot-separated for a nested one) in `value`.
fn field_value(value: &Value, field: &str) -> Option<Value> {
    field
        .split('.')
        .try_fold(value, |value, key| value.get(key))
        .cloned()
}

/// A probe's value of `field`, `null` when absent.
fn probe_field<P: Serialize>(probe: &P, field: &str) -> CloudResult<Value> {
    let value = serde_json::to_value(probe)?;
    Ok(field_value(&value, field).unwrap_or(Value::Null))
}

/// How a state reads in progress and messages: strings bare, `-` when absent.
fn state_label(state: &Value) -> String {
    match state {
        Value::String(state) => state.clone(),
        Value::Null => ABSENT.to_string(),
        other => other.to_string(),
    }
}

/// What a command prints once its wait has ended.
#[must_use = "call `print`, which prints the value and then returns the wait's error"]
pub(crate) struct Settled<T> {
    value: T,
    next: Option<NextStep>,
    error: Option<CloudError>,
}

impl<T> Settled<T> {
    fn accepted(value: T, next: NextStep, error: Option<CloudError>) -> Self {
        Self {
            value,
            next: Some(next),
            error,
        }
    }

    fn completed(value: T) -> Self {
        Self {
            value,
            next: None,
            error: None,
        }
    }

    /// Prints with `print`, then returns the wait's error if it failed: the
    /// change was made, so its result is printed either way. `next` is `None`
    /// exactly when the wait completed.
    pub(crate) fn print(
        self,
        print: impl FnOnce(T, Option<NextStep>) -> CloudResult<()>,
    ) -> CloudResult<()> {
        print(self.value, self.next)?;
        self.error.map_or(Ok(()), Err)
    }
}

/// Stderr progress of one wait phase.
pub(crate) struct Progress<'a> {
    json: bool,
    /// Repeat unchanged states (an interactive terminal shows the wait is alive).
    verbose: bool,
    subject: &'a Subject,
    next: &'a NextStep,
    started: Instant,
    last: PollProgress,
}

#[derive(Serialize)]
#[serde(tag = "event", rename_all = "snake_case")]
enum Event<'a> {
    WaitStart {
        resource: &'a str,
        id: &'a str,
        operation: &'a str,
        timeout_seconds: u64,
        next: &'a NextStep,
    },
    WaitState {
        resource: &'a str,
        id: &'a str,
        state: &'a str,
        elapsed_seconds: u64,
        #[serde(skip_serializing_if = "Option::is_none")]
        note: Option<&'a str>,
    },
}

impl<'a> Progress<'a> {
    fn new(json: bool, verbose: bool, subject: &'a Subject, next: &'a NextStep) -> Self {
        Self {
            json,
            verbose,
            subject,
            next,
            started: Instant::now(),
            last: PollProgress::default(),
        }
    }

    fn emit_start(&self, timeout: Duration) {
        eprintln!("{}", self.start_line(timeout));
    }

    fn start_line(&self, timeout: Duration) -> String {
        if self.json {
            json_line(&Event::WaitStart {
                resource: self.subject.resource,
                id: &self.subject.id,
                operation: self.subject.operation,
                timeout_seconds: whole_seconds(timeout),
                next: self.next,
            })
        } else {
            format!(
                "Waiting up to {}s for {}; check it with `{}`",
                whole_seconds(timeout),
                self.subject.what,
                self.next.command
            )
        }
    }

    /// Reports the state a probe read; repeats are dropped.
    pub(crate) fn state(&mut self, state: &str, note: Option<&str>) {
        if let Some(line) = self.state_line(state, note) {
            eprintln!("{line}");
        }
    }

    fn state_line(&mut self, state: &str, note: Option<&str>) -> Option<String> {
        if self.json {
            let changed = self.last.previous_state.as_deref() != Some(state);
            self.last.previous_state = Some(state.to_string());
            changed.then(|| {
                json_line(&Event::WaitState {
                    resource: self.subject.resource,
                    id: &self.subject.id,
                    state,
                    elapsed_seconds: self.started.elapsed().as_secs(),
                    note,
                })
            })
        } else {
            let line = self.last.render(state, self.verbose)?;
            Some(match note {
                Some(note) => format!("{line} ({note})"),
                None => line,
            })
        }
    }
}

/// What is left of a deadline, rounded up: a fresh 600 s bound reads 600.
fn whole_seconds(duration: Duration) -> u64 {
    duration.as_millis().div_ceil(1_000) as u64
}

fn json_line(event: &Event) -> String {
    serde_json::to_string(event).unwrap_or_default()
}

pub(super) struct Wait<'a> {
    /// Names the change waited on, e.g. "the stop of service <ID>".
    pub what: &'a str,
    /// Shared by every phase of the command ([`Waiter::deadline`]).
    pub deadline: Deadline,
    /// Appended to a timeout: how to check on, or resume, the change.
    pub hint: &'a str,
    /// Sleep one interval before the first probe, for a change just requested.
    pub settle_first: bool,
}

/// Why the last probe before a timeout read no state, so the timeout can say so.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Stall {
    RateLimited,
    Failing,
}

/// What a failed probe means for the wait.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ProbeFailure {
    RateLimited,
    Transient,
    Fatal,
}

impl ProbeFailure {
    fn of(error: &CloudError) -> Self {
        match error.failure.map(|failure| failure.kind) {
            Some(FailureKind::RateLimited) => Self::RateLimited,
            Some(FailureKind::Transport | FailureKind::Timeout | FailureKind::Http5xx) => {
                Self::Transient
            }
            _ => Self::Fatal,
        }
    }
}

/// The resolved pacing of one wait.
#[derive(Debug, Clone, Copy)]
struct Pace {
    interval: Duration,
    cap: Duration,
    jitter: f64,
}

impl Pace {
    fn resolve(interval: Duration) -> Self {
        let interval =
            crate::timing::duration_override(crate::timing::WAIT_POLL_INTERVAL_ENV, interval);
        Self::new(interval, BACKOFF_JITTER)
    }

    fn new(interval: Duration, jitter: f64) -> Self {
        Self {
            interval,
            cap: interval
                .saturating_mul(BACKOFF_CAP_INTERVALS)
                .min(BACKOFF_CAP),
            jitter,
        }
    }
}

/// Probes with `fetch` until `classify` reports done or failed, or the wait's
/// deadline passes. `observe` sees every probe that returned a value. For a
/// phase that is not one field of one resource; see the module docs.
pub(super) async fn wait_for<T, Fut, F, C, O>(
    wait: Wait<'_>,
    fetch: F,
    classify: C,
    observe: O,
) -> CloudResult<T>
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = CloudResult<T>>,
    C: Fn(&T) -> CloudResult<Outcome>,
    O: FnMut(&T, &Outcome),
{
    let value = run(
        Pace::resolve(POLL_INTERVAL),
        wait,
        fetch,
        classify,
        observe,
        None,
        crate::failure::note_retry,
    )
    .await?;
    Ok(value.expect("a wait with no completing error code ends with a value"))
}

/// The loop. `Ok(None)` means a probe failed with `gone`.
async fn run<T, Fut, F, C, O, R>(
    pace: Pace,
    wait: Wait<'_>,
    mut fetch: F,
    classify: C,
    mut observe: O,
    gone: Option<CloudErrorCode>,
    mut note_retry: R,
) -> CloudResult<Option<T>>
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = CloudResult<T>>,
    C: Fn(&T) -> CloudResult<Outcome>,
    O: FnMut(&T, &Outcome),
    R: FnMut(),
{
    let budget = wait.deadline.budget;
    let mut backoff = Backoff::new(pace.interval, pace.cap)
        .with_jitter(pace.jitter)
        .with_deadline(wait.deadline.at);
    let timed_out = |last_state: Option<&str>, stall: Option<Stall>| {
        timeout_error(wait.what, budget, last_state, stall, wait.hint)
    };
    if wait.settle_first {
        tokio::time::sleep(pace.interval.min(backoff.remaining())).await;
    }
    let mut last_state: Option<String> = None;
    let mut transient_failures = 0;
    loop {
        // The HTTP client has no timeout of its own: a stalled probe must not
        // outlive the deadline either, past the grace the last check gets.
        let limit = backoff.remaining().max(PROBE_GRACE);
        let Ok(probed) = tokio::time::timeout(limit, fetch()).await else {
            return Err(timed_out(last_state.as_deref(), None));
        };
        match probed {
            Ok(value) => {
                backoff.reset();
                transient_failures = 0;
                let outcome = classify(&value)?;
                observe(&value, &outcome);
                match outcome {
                    Outcome::Done => return Ok(Some(value)),
                    Outcome::Failed(reason, code) => {
                        let message = format!("{} failed: {reason}", wait.what);
                        return Err(CloudError::new(message.clone())
                            .with_details(CloudErrorDetail::new(code, message)));
                    }
                    Outcome::Pending(state) => last_state = Some(state),
                }
                if backoff.expired() {
                    return Err(timed_out(last_state.as_deref(), None));
                }
                tokio::time::sleep(pace.interval.min(backoff.remaining())).await;
            }
            // A deleted resource is gone: decided before the error is classified.
            Err(error) if gone.is_some_and(|code| error.code() == code) => return Ok(None),
            Err(error) => {
                let (stall, delay) = match ProbeFailure::of(&error) {
                    ProbeFailure::Fatal => return Err(error),
                    ProbeFailure::RateLimited => {
                        // Honour `Retry-After`, but never probe faster than the poll interval.
                        let requested = error.retry_after.map(|delay| delay.max(pace.interval));
                        (Stall::RateLimited, backoff.next_delay_or(requested))
                    }
                    ProbeFailure::Transient => {
                        transient_failures += 1;
                        if transient_failures >= MAX_TRANSIENT_FAILURES {
                            return Err(error);
                        }
                        (Stall::Failing, backoff.next_delay())
                    }
                };
                if backoff.expired() {
                    return Err(timed_out(last_state.as_deref(), Some(stall)));
                }
                note_retry();
                tokio::time::sleep(delay).await;
            }
        }
    }
}

/// The timeout error for a wait whose last probe read `last_state`.
#[cfg(test)]
pub(super) fn wait_timeout_error(
    what: &str,
    timeout: Duration,
    last_state: &str,
    hint: &str,
) -> CloudError {
    timeout_error(what, timeout, Some(last_state), None, hint)
}

fn timeout_error(
    what: &str,
    timeout: Duration,
    last_state: Option<&str>,
    stall: Option<Stall>,
    hint: &str,
) -> CloudError {
    let seen = match last_state {
        Some(state) => format!("last state: {state}"),
        None => "no state read yet".to_string(),
    };
    let stalled = match stall {
        None => "",
        Some(Stall::RateLimited) => "; the API was rate limiting the status checks",
        Some(Stall::Failing) => "; the status checks were failing",
    };
    CloudError::new(format!(
        "{what} did not finish within {}s ({seen}{stalled}); {hint}",
        timeout.as_secs()
    ))
    .with_failure(ApiFailure::new(FailureKind::Timeout))
}

/// Emits a progress line only on state transitions unless `verbose` is set.
#[derive(Default)]
pub(super) struct PollProgress {
    previous_state: Option<String>,
}

impl PollProgress {
    pub(super) fn render(&mut self, state: &str, verbose: bool) -> Option<String> {
        let changed = self.previous_state.as_deref() != Some(state);
        self.previous_state = Some(state.to_string());
        (verbose || changed).then(|| format!("  state: {state}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cloud::client::Result as CloudResult;
    use std::cell::RefCell;

    const WHAT: &str = "the test wait";
    const HINT: &str = "check `clickhousectl cloud clickhouse get --clickhouse svc-1`";

    fn ms(value: u64) -> Duration {
        Duration::from_millis(value)
    }

    /// One scripted probe result.
    #[derive(Clone)]
    enum Step {
        State(&'static str),
        Fail(FailureKind, Option<Duration>),
    }
    use Step::{Fail, State};

    fn probe_error(kind: FailureKind, retry_after: Option<Duration>) -> CloudError {
        CloudError {
            retry_after,
            ..CloudError::new(format!("probe failed: {}", kind.as_str()))
                .with_failure(ApiFailure::new(kind))
        }
    }

    struct Run {
        result: CloudResult<&'static str>,
        /// Paused-clock time of each probe since the wait began.
        probes: Vec<Duration>,
        observed: usize,
        retries: usize,
    }

    /// Runs a wait on a paused clock whose probes follow `steps` (repeating the
    /// last); `"done"` and `"failed"` states end it.
    async fn run_steps(steps: &[Step], pace: Pace, timeout: Duration, settle_first: bool) -> Run {
        let probes = RefCell::new(Vec::new());
        let mut observed = 0;
        let mut retries = 0;
        let started = Instant::now();
        let result = run(
            pace,
            Wait {
                what: WHAT,
                deadline: Deadline::after(timeout),
                hint: HINT,
                settle_first,
            },
            || {
                let mut probes = probes.borrow_mut();
                let step = steps[probes.len().min(steps.len() - 1)].clone();
                probes.push(started.elapsed());
                async move {
                    match step {
                        State(state) => Ok(state),
                        Fail(kind, retry_after) => Err(probe_error(kind, retry_after)),
                    }
                }
            },
            |state| {
                Ok(match *state {
                    "done" => Outcome::Done,
                    "failed" => Outcome::Failed("it broke".into(), CloudErrorCode::Other),
                    pending => Outcome::Pending(pending.into()),
                })
            },
            |_, _| observed += 1,
            None,
            || retries += 1,
        )
        .await
        .map(|value| value.expect("no completing error code"));
        Run {
            result,
            probes: probes.into_inner(),
            observed,
            retries,
        }
    }

    /// 1 s polls, no jitter.
    fn steady() -> Pace {
        Pace::new(ms(1_000), 0.0)
    }

    /// A deadline long enough never to be reached.
    const LONG: Duration = Duration::from_secs(600);

    fn at(values: &[u64]) -> Vec<Duration> {
        values.iter().copied().map(ms).collect()
    }

    #[tokio::test(start_paused = true)]
    async fn wait_for_returns_the_value_that_finished_it() {
        let run = run_steps(
            &[State("stopping"), State("stopping"), State("done")],
            steady(),
            LONG,
            false,
        )
        .await;
        assert_eq!(run.result.unwrap(), "done");
        assert_eq!(run.probes, at(&[0, 1_000, 2_000]));
        assert_eq!(run.observed, 3, "every successful probe is observed");
        assert_eq!(run.retries, 0);
    }

    #[tokio::test(start_paused = true)]
    async fn settle_first_sleeps_one_interval_before_the_first_probe() {
        let run = run_steps(&[State("done")], steady(), LONG, true).await;
        assert_eq!(run.probes, at(&[1_000]));
    }

    #[tokio::test(start_paused = true)]
    async fn wait_for_stops_at_a_failed_state_with_its_code() {
        let run = run_steps(&[State("stopping"), State("failed")], steady(), LONG, false).await;
        let error = run.result.unwrap_err();
        assert_eq!(run.probes.len(), 2);
        assert!(error.message.starts_with(WHAT), "{error}");
        assert_eq!(error.details.unwrap().code, CloudErrorCode::Other);
    }

    #[tokio::test(start_paused = true)]
    async fn wait_for_times_out_naming_the_last_state_and_the_hint() {
        let pace = Pace::new(Duration::ZERO, 0.0);
        let run = run_steps(
            &[State("starting"), State("stopping")],
            pace,
            Duration::ZERO,
            false,
        )
        .await;
        let error = run.result.unwrap_err();
        assert_eq!(run.probes.len(), 1, "a spent deadline still probes once");
        assert_eq!(error.failure.unwrap().kind, FailureKind::Timeout);
        assert_eq!(
            error.message,
            wait_timeout_error(WHAT, Duration::ZERO, "starting", HINT).message
        );
        assert!(error.message.starts_with(WHAT), "{error}");
        assert!(error.message.contains("starting"), "{error}");
        assert!(error.message.ends_with(HINT), "{error}");
    }

    /// A wait whose one probe answers `"done"` after `delay`, settling one
    /// 1 s interval first; the result and when it ended.
    async fn slow_probe(
        timeout: Duration,
        delay: Duration,
    ) -> (CloudResult<&'static str>, Duration) {
        let started = Instant::now();
        let result = run(
            steady(),
            Wait {
                what: WHAT,
                deadline: Deadline::after(timeout),
                hint: HINT,
                settle_first: true,
            },
            || async move {
                tokio::time::sleep(delay).await;
                Ok("done")
            },
            |_| Ok(Outcome::Done),
            |_, _| {},
            None,
            || {},
        )
        .await
        .map(|value| value.expect("no completing error code"));
        (result, started.elapsed())
    }

    #[tokio::test(start_paused = true)]
    async fn a_probe_past_its_grace_times_out() {
        // 1 s settle, then a probe that would answer at 11 s: cut off at the
        // 5 s grace, past the 2.5 s deadline.
        let (result, elapsed) = slow_probe(ms(2_500), ms(10_000)).await;
        let error = result.unwrap_err();
        assert_eq!(elapsed, ms(1_000) + PROBE_GRACE);
        assert_eq!(error.failure.unwrap().kind, FailureKind::Timeout);
        assert_eq!(error.code(), CloudErrorCode::Timeout);
        assert!(error.message.ends_with(HINT), "{error}");

        // With more time left than the grace, the deadline cuts it off.
        let (result, elapsed) = slow_probe(ms(20_000), ms(30_000)).await;
        assert_eq!(result.unwrap_err().code(), CloudErrorCode::Timeout);
        assert_eq!(elapsed, ms(20_000));
    }

    #[tokio::test(start_paused = true)]
    async fn the_check_due_at_the_deadline_still_reads_the_state() {
        // The 1 s settle spends the whole 1 s deadline; the probe answers 3 s
        // later, within its grace.
        let (result, elapsed) = slow_probe(ms(1_000), ms(3_000)).await;
        assert_eq!(result.unwrap(), "done");
        assert_eq!(elapsed, ms(4_000));
    }

    #[tokio::test(start_paused = true)]
    async fn a_rate_limited_probe_waits_for_retry_after_and_keeps_waiting() {
        let run = run_steps(
            &[
                State("stopping"),
                Fail(FailureKind::RateLimited, Some(ms(7_000))),
                State("done"),
            ],
            steady(),
            LONG,
            false,
        )
        .await;
        assert_eq!(run.result.unwrap(), "done");
        assert_eq!(run.probes, at(&[0, 1_000, 8_000]));
        assert_eq!(run.retries, 1, "one retried probe");
    }

    #[tokio::test(start_paused = true)]
    async fn a_retry_after_shorter_than_the_interval_waits_the_interval() {
        let run = run_steps(
            &[Fail(FailureKind::RateLimited, Some(ms(10))), State("done")],
            steady(),
            LONG,
            false,
        )
        .await;
        assert_eq!(run.probes, at(&[0, 1_000]));
    }

    #[tokio::test(start_paused = true)]
    async fn rate_limits_without_retry_after_back_off_with_no_failure_cap() {
        let mut steps = vec![Fail(FailureKind::RateLimited, None); 8];
        steps.push(State("done"));
        let run = run_steps(&steps, steady(), LONG, false).await;
        assert_eq!(run.result.unwrap(), "done", "429s never exhaust the wait");
        // Doubling from the 1 s interval to the 12-interval cap.
        assert_eq!(
            run.probes,
            at(&[
                0, 1_000, 3_000, 7_000, 15_000, 27_000, 39_000, 51_000, 63_000
            ])
        );
        assert_eq!(run.retries, 8);
    }

    #[test]
    fn the_cap_is_twelve_intervals_up_to_a_minute() {
        assert_eq!(Pace::new(ms(5_000), 0.0).cap, BACKOFF_CAP);
        assert_eq!(Pace::new(ms(100), 0.0).cap, ms(1_200));
        assert_eq!(Pace::new(ms(30_000), 0.0).cap, BACKOFF_CAP);
    }

    #[tokio::test(start_paused = true)]
    async fn back_off_is_jittered_within_its_bounds() {
        let pace = Pace::new(ms(1_000), BACKOFF_JITTER);
        let mut steps = vec![Fail(FailureKind::RateLimited, None); 4];
        steps.push(State("done"));
        let run = run_steps(&steps, pace, LONG, false).await;
        let gaps: Vec<Duration> = run.probes.windows(2).map(|w| w[1] - w[0]).collect();
        for (gap, exponential) in gaps.iter().zip([1_000, 2_000, 4_000, 8_000]) {
            assert!(
                (ms(exponential * 4 / 5)..=ms(exponential)).contains(gap),
                "{gap:?} outside 80-100% of {exponential} ms"
            );
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_retry_after_past_the_deadline_is_clamped_and_reported_as_rate_limited() {
        let timeout = ms(10_000);
        let run = run_steps(
            &[
                State("stopping"),
                Fail(FailureKind::RateLimited, Some(Duration::from_secs(3_600))),
            ],
            steady(),
            timeout,
            false,
        )
        .await;
        let error = run.result.unwrap_err();
        assert_eq!(
            run.probes,
            at(&[0, 1_000, 10_000]),
            "the hour-long Retry-After was cut to the deadline"
        );
        assert_eq!(error.failure.unwrap().kind, FailureKind::Timeout);
        assert_eq!(
            error.message,
            timeout_error(
                WHAT,
                timeout,
                Some("stopping"),
                Some(Stall::RateLimited),
                HINT
            )
            .message
        );
        assert_ne!(
            error.message,
            wait_timeout_error(WHAT, timeout, "stopping", HINT).message,
            "the timeout says the checks were rate limited"
        );
        assert!(error.message.contains("stopping"), "{error}");
    }

    #[tokio::test(start_paused = true)]
    async fn a_timeout_while_probes_fail_says_so() {
        let timeout = ms(2_500);
        let run = run_steps(
            &[Fail(FailureKind::Http5xx, None)],
            steady(),
            timeout,
            false,
        )
        .await;
        let error = run.result.unwrap_err();
        assert_eq!(run.probes, at(&[0, 1_000, 2_500]));
        assert_eq!(error.failure.unwrap().kind, FailureKind::Timeout);
        assert_eq!(
            error.message,
            timeout_error(WHAT, timeout, None, Some(Stall::Failing), HINT).message
        );
    }

    #[tokio::test(start_paused = true)]
    async fn five_transient_failures_in_a_row_report_the_last_one() {
        for kind in [
            FailureKind::Transport,
            FailureKind::Timeout,
            FailureKind::Http5xx,
        ] {
            let run = run_steps(
                &[State("stopping"), Fail(kind, None)],
                steady(),
                LONG,
                false,
            )
            .await;
            let error = run.result.unwrap_err();
            assert_eq!(error.failure.unwrap().kind, kind, "the probe's own error");
            assert_eq!(error.message, probe_error(kind, None).message);
            assert_eq!(run.probes.len(), 1 + MAX_TRANSIENT_FAILURES as usize);
            assert_eq!(run.retries, MAX_TRANSIENT_FAILURES as usize - 1);
            assert_eq!(
                run.probes,
                at(&[0, 1_000, 2_000, 4_000, 8_000, 16_000]),
                "{kind:?} backs off from the interval"
            );
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_successful_probe_resets_the_failure_count_and_the_back_off() {
        let four = || vec![Fail(FailureKind::Transport, None); 4];
        let mut steps = four();
        steps.push(State("stopping"));
        steps.extend(four());
        steps.push(State("done"));
        let run = run_steps(&steps, steady(), LONG, false).await;
        assert_eq!(run.result.unwrap(), "done");
        assert_eq!(
            run.probes,
            at(&[
                0, 1_000, 3_000, 7_000, 15_000, // four failures, then a state
                16_000, 17_000, 19_000, 23_000, 31_000, // the same back-off again
            ])
        );
        assert_eq!(run.retries, 8);
    }

    #[tokio::test(start_paused = true)]
    async fn other_probe_errors_fail_at_once() {
        for kind in [
            FailureKind::Http4xx,
            FailureKind::Other,
            FailureKind::Io,
            FailureKind::SqlError,
            FailureKind::ServiceStopped,
        ] {
            let run = run_steps(&[Fail(kind, None)], steady(), LONG, false).await;
            let error = run.result.unwrap_err();
            assert_eq!(error.failure.unwrap().kind, kind);
            assert_eq!(run.probes.len(), 1, "{kind:?}");
            assert_eq!(run.retries, 0);
        }
    }

    #[test]
    fn probe_failures_are_classified_from_the_failure_kind_only() {
        let cases = [
            (FailureKind::RateLimited, ProbeFailure::RateLimited),
            (FailureKind::Transport, ProbeFailure::Transient),
            (FailureKind::Timeout, ProbeFailure::Transient),
            (FailureKind::Http5xx, ProbeFailure::Transient),
            (FailureKind::Http4xx, ProbeFailure::Fatal),
            (FailureKind::Other, ProbeFailure::Fatal),
        ];
        for (kind, expected) in cases {
            assert_eq!(ProbeFailure::of(&probe_error(kind, None)), expected);
        }
        // A message that reads like a rate limit is not one.
        assert_eq!(
            ProbeFailure::of(&CloudError::new("429 TOO_MANY_REQUESTS: rate limited")),
            ProbeFailure::Fatal
        );
    }

    #[test]
    fn statuses_map_to_the_probe_failures_they_should() {
        use crate::failure::classify_api_error;
        let of = |status: u16| {
            let failure = classify_api_error(&clickhouse_cloud_api::Error::Api {
                status,
                message: String::new(),
            });
            ProbeFailure::of(&CloudError::new("probe").with_failure(failure))
        };
        assert_eq!(of(429), ProbeFailure::RateLimited);
        for status in [408, 500, 502, 503, 504] {
            assert_eq!(of(status), ProbeFailure::Transient, "{status}");
        }
        for status in [400, 401, 403, 404, 409] {
            assert_eq!(of(status), ProbeFailure::Fatal, "{status}");
        }
    }

    #[test]
    fn a_requested_timeout_ignores_the_override_default() {
        let requested = Duration::from_secs(42);
        assert_eq!(WaitTimeout::Requested(requested).resolve(), requested);
    }

    #[test]
    fn wait_timeout_defaults_to_the_overridable_bound_and_keeps_a_given_one() {
        assert_eq!(
            WaitTimeout::from_flag(None),
            WaitTimeout::Default(DEFAULT_WAIT_TIMEOUT)
        );
        assert_eq!(
            WaitTimeout::from_flag(Some(30)),
            WaitTimeout::Requested(Duration::from_secs(30))
        );
        assert_eq!(DEFAULT_WAIT_TIMEOUT, Duration::from_secs(600));
    }

    /// Every Cloud `--wait-timeout` means one thing, so it has one help line,
    /// whether its wait is opt-in or built in.
    #[test]
    fn every_cloud_wait_timeout_has_the_shared_help() {
        use clap::CommandFactory;
        fn visit(command: &clap::Command, path: &str, found: &mut Vec<String>) {
            if let Some(arg) = command
                .get_arguments()
                .find(|arg| arg.get_long() == Some("wait-timeout"))
            {
                assert_eq!(
                    arg.get_help().map(ToString::to_string).as_deref(),
                    Some(WAIT_TIMEOUT_HELP),
                    "{path}"
                );
                found.push(path.to_string());
            }
            for child in command.get_subcommands() {
                visit(child, &format!("{path} {}", child.get_name()), found);
            }
        }
        let root = crate::cli::Cli::command();
        let mut found = Vec::new();
        visit(root.find_subcommand("cloud").unwrap(), "cloud", &mut found);
        assert!(
            found.contains(&"cloud clickhouse start".to_string()),
            "{found:?}"
        );
    }

    #[test]
    fn poll_progress_collapses_repeats_but_keeps_transitions() {
        let mut progress = PollProgress::default();
        assert_eq!(
            progress.render("stopping", false).as_deref(),
            Some("  state: stopping")
        );
        assert_eq!(progress.render("stopping", false), None);
        assert_eq!(
            progress.render("running", false).as_deref(),
            Some("  state: running")
        );
        assert_eq!(
            progress.render("stopped", false).as_deref(),
            Some("  state: stopped")
        );
    }

    #[test]
    fn poll_progress_keeps_repeats_in_verbose_mode() {
        let mut progress = PollProgress::default();
        assert!(progress.render("stopping", true).is_some());
        assert!(progress.render("stopping", true).is_some());
    }

    // The `NextStep` executor.

    /// A probe result: a resource whose `state` (and `size`) the spec reads.
    #[derive(Debug, Clone, PartialEq, Serialize)]
    struct Probe {
        #[serde(skip_serializing_if = "Option::is_none")]
        state: Option<Value>,
        id: &'static str,
    }

    fn probe(state: impl Into<Value>) -> Probe {
        Probe {
            state: Some(state.into()),
            id: "res-1",
        }
    }

    fn next(until: &[Value], fail_on: &[Value]) -> NextStep {
        NextStep::poll(&["thing", "get", "--thing", "res-1"], "org-1", "state")
            .until(until)
            .fail_on(fail_on)
            .every(1)
    }

    fn subject() -> Subject {
        Subject::new("thing", "res-1", "start", "the start of thing res-1")
    }

    fn not_found() -> CloudError {
        CloudError::new("thing res-1 was not found")
            .with_failure(ApiFailure::new(FailureKind::Http4xx))
            .with_details(CloudErrorDetail::new(
                CloudErrorCode::ResourceNotFound,
                "thing res-1 was not found",
            ))
    }

    /// One scripted probe of a completion.
    #[derive(Clone)]
    enum Read {
        Value(Probe),
        Error(fn() -> CloudError),
    }

    /// A probe closure that answers `reads` in order (repeating the last) and
    /// counts its calls.
    fn scripted(
        reads: Vec<Read>,
    ) -> (
        std::rc::Rc<Cell<usize>>,
        impl FnMut() -> std::future::Ready<CloudResult<Probe>>,
    ) {
        let calls = std::rc::Rc::new(Cell::new(0));
        let counter = calls.clone();
        let probe = move || {
            let index = counter.get();
            counter.set(index + 1);
            std::future::ready(match reads[index.min(reads.len() - 1)].clone() {
                Read::Value(value) => Ok(value),
                Read::Error(error) => Err(error()),
            })
        };
        (calls, probe)
    }

    fn values(reads: &[Value]) -> Vec<Read> {
        reads
            .iter()
            .cloned()
            .map(|state| Read::Value(probe(state)))
            .collect()
    }

    fn waiter(requested: bool) -> Waiter {
        Waiter::new(
            requested,
            WaitTimeout::Requested(Duration::from_secs(60)),
            true,
        )
    }

    /// `(value, next, error)` of a settled wait, read through `print`.
    fn printed<T>(settled: Settled<T>) -> (T, Option<NextStep>, Option<CloudError>) {
        let mut printed = None;
        let error = settled
            .print(|value, next| {
                printed = Some((value, next));
                Ok(())
            })
            .err();
        let (value, next) = printed.expect("print always prints");
        (value, next, error)
    }

    fn classify_all(spec: &Spec, guard: &Guard, states: &[Value]) -> Vec<&'static str> {
        states
            .iter()
            .map(|state| match spec.classify(state, guard) {
                Outcome::Done => "done",
                Outcome::Pending(_) => "pending",
                Outcome::Failed(_, code) => {
                    assert_eq!(code, CloudErrorCode::OperationFailed);
                    "failed"
                }
            })
            .collect()
    }

    fn spec_of<F>(completion: &Completion<F>) -> Spec<'_> {
        Spec::of(&completion.next, &completion.notes)
    }

    #[test]
    fn the_classifier_maps_until_fail_on_and_everything_else() {
        let completion =
            Completion::new(subject(), next(&["running".into()], &["failed".into()]), ());
        let spec = spec_of(&completion);
        let guard = Guard::new(false, None, &spec);
        assert_eq!(
            classify_all(
                &spec,
                &guard,
                &[
                    "running".into(),
                    "failed".into(),
                    "starting".into(),
                    Value::Null,
                    "Running".into()
                ]
            ),
            ["done", "failed", "pending", "pending", "pending"],
            "values match exactly, and an absent field is pending"
        );
    }

    #[test]
    fn the_classifier_reads_booleans_and_requested_values() {
        // `postgres promote`: isPrimary true.
        let promote = Completion::new(subject(), next(&[true.into()], &[]), ());
        let spec = spec_of(&promote);
        let guard = Guard::new(false, None, &spec);
        assert_eq!(
            classify_all(&spec, &guard, &[false.into(), "true".into(), true.into()]),
            ["pending", "pending", "done"]
        );
        // `postgres update --size`: until the size just requested.
        let resize = Completion::new(subject(), next(&["m".into()], &[]), ());
        let spec = spec_of(&resize);
        let guard = Guard::new(false, None, &spec);
        assert_eq!(
            classify_all(&spec, &guard, &["s".into(), "m".into()]),
            ["pending", "done"]
        );
        // `cdc-scaling update`: a number.
        let scale = Completion::new(subject(), next(&[2000.into()], &[]), ());
        let spec = spec_of(&scale);
        let guard = Guard::new(false, None, &spec);
        assert_eq!(
            classify_all(&spec, &guard, &[1000.into(), 2000.into()]),
            ["pending", "done"]
        );
    }

    #[test]
    fn a_spec_with_no_until_values_never_completes_on_a_value() {
        let delete = Completion::new(subject(), next(&[], &[]), ());
        let spec = spec_of(&delete);
        let guard = Guard::new(false, None, &spec);
        assert_eq!(
            classify_all(&spec, &guard, &["deleting".into(), "running".into()]),
            ["pending", "pending"]
        );
    }

    #[test]
    fn require_change_waits_for_a_pending_or_a_different_value() {
        let until: [Value; 2] = ["Running".into(), "Completed".into()];
        let completion =
            Completion::new(subject(), next(&until, &["Failed".into()]), ()).require_change();
        let spec = spec_of(&completion);

        // Accepted while already Running: Running no longer counts at once.
        let guard = Guard::new(true, Some("Running".into()), &spec);
        assert_eq!(
            classify_all(&spec, &guard, &["Running".into(), "Running".into()]),
            ["pending", "pending"]
        );
        // ...but a different until value does.
        assert_eq!(classify_all(&spec, &guard, &["Completed".into()]), ["done"]);

        // A pending state arms it; Running then counts.
        let guard = Guard::new(true, Some("Running".into()), &spec);
        assert_eq!(
            classify_all(
                &spec,
                &guard,
                &["Running".into(), "Setup".into(), "Running".into()]
            ),
            ["pending", "pending", "done"]
        );

        // Accepted in a pending state: the change has visibly begun.
        let guard = Guard::new(true, Some("Setup".into()), &spec);
        assert_eq!(classify_all(&spec, &guard, &["Running".into()]), ["done"]);

        // No accepted value: only a pending state arms it.
        let guard = Guard::new(true, None, &spec);
        assert_eq!(
            classify_all(
                &spec,
                &guard,
                &["Running".into(), "Setup".into(), "Running".into()]
            ),
            ["pending", "pending", "done"]
        );

        // A failure fails whatever the guard says.
        let guard = Guard::new(true, Some("Running".into()), &spec);
        assert_eq!(classify_all(&spec, &guard, &["Failed".into()]), ["failed"]);
    }

    #[test]
    fn accepted_while_failed_excuses_the_accepted_failure_until_it_changes() {
        let completion =
            Completion::new(subject(), next(&["Running".into()], &["Failed".into()]), ())
                .accepted_while_failed();
        let spec = spec_of(&completion);
        let accepted_failed = || {
            Guard::new(false, Some("Failed".into()), &spec)
                .excusing_accepted_failure(completion.accepted_while_failed)
        };

        // Accepted while Failed: Failed is pending until the pipe moves.
        assert_eq!(
            classify_all(
                &spec,
                &accepted_failed(),
                &["Failed".into(), "Running".into()]
            ),
            ["pending", "done"]
        );
        // Once another value is seen, Failed fails again.
        assert_eq!(
            classify_all(
                &spec,
                &accepted_failed(),
                &["Failed".into(), "Starting".into(), "Failed".into()]
            ),
            ["pending", "pending", "failed"]
        );
        // Accepted in a pending state: Failed fails at once.
        let guard = Guard::new(false, Some("Starting".into()), &spec)
            .excusing_accepted_failure(completion.accepted_while_failed);
        assert_eq!(classify_all(&spec, &guard, &["Failed".into()]), ["failed"]);

        // Without the opt-in an accepted failure still fails (`create`).
        let guard =
            Guard::new(false, Some("Failed".into()), &spec).excusing_accepted_failure(false);
        assert_eq!(classify_all(&spec, &guard, &["Failed".into()]), ["failed"]);
    }

    #[test]
    fn accepted_while_failed_combines_with_require_change() {
        let until: [Value; 2] = ["Running".into(), "Completed".into()];
        let completion = Completion::new(subject(), next(&until, &["Failed".into()]), ())
            .require_change()
            .accepted_while_failed();
        let spec = spec_of(&completion);
        let guard = Guard::new(true, Some("Failed".into()), &spec)
            .excusing_accepted_failure(completion.accepted_while_failed);
        assert_eq!(
            classify_all(&spec, &guard, &["Failed".into(), "Running".into()]),
            ["pending", "done"]
        );
    }

    #[test]
    fn a_note_names_a_state_that_waits_on_someone() {
        let completion = Completion::new(subject(), next(&["Ready".into()], &[]), ())
            .note(&"PendingAcceptance", "waiting for the owner to accept it");
        let spec = spec_of(&completion);
        let guard = Guard::new(false, None, &spec);
        let Outcome::Pending(label) = spec.classify(&"PendingAcceptance".into(), &guard) else {
            panic!("pending");
        };
        assert!(label.contains("PendingAcceptance"), "{label}");
        assert!(label.contains("waiting for the owner"), "{label}");
        assert_eq!(spec.note(&"Provisioning".into()), None);
    }

    #[test]
    fn fields_are_read_by_name_or_dotted_path() {
        let value = serde_json::json!({"state": "running", "service": {"state": "idle"}});
        assert_eq!(field_value(&value, "state"), Some("running".into()));
        assert_eq!(field_value(&value, "service.state"), Some("idle".into()));
        assert_eq!(field_value(&value, "missing"), None);
        assert_eq!(state_label(&Value::Null), ABSENT);
        assert_eq!(state_label(&true.into()), "true");
        assert_eq!(state_label(&"running".into()), "running");
    }

    fn running_completion<F>(probe: F) -> Completion<F> {
        Completion::new(
            subject(),
            next(&["running".into()], &["failed".into()]),
            probe,
        )
    }

    #[tokio::test(start_paused = true)]
    async fn settle_without_wait_returns_the_accepted_value_and_next_without_probing() {
        let (calls, read) = scripted(values(&["running".into()]));
        let completion = running_completion(read);
        let expected = completion.next.clone();
        let (value, next, error) =
            printed(waiter(false).settle(probe("starting"), completion).await);
        assert_eq!(value, probe("starting"));
        assert_eq!(next, Some(expected));
        assert!(error.is_none());
        assert_eq!(calls.get(), 0);
    }

    #[tokio::test(start_paused = true)]
    async fn settle_with_wait_returns_the_final_probe_and_no_next() {
        let (calls, read) = scripted(values(&["starting".into(), "running".into()]));
        let (value, next, error) = printed(
            waiter(true)
                .settle(probe("starting"), running_completion(read))
                .await,
        );
        assert_eq!(value, probe("running"));
        assert!(next.is_none());
        assert!(error.is_none());
        assert_eq!(calls.get(), 2);
    }

    #[tokio::test(start_paused = true)]
    async fn settle_completes_at_once_when_the_accepted_value_is_done() {
        let (calls, read) = scripted(values(&["starting".into()]));
        let (value, next, error) = printed(
            waiter(true)
                .settle(probe("running"), running_completion(read))
                .await,
        );
        assert_eq!(value, probe("running"));
        assert!(next.is_none() && error.is_none());
        assert_eq!(calls.get(), 0, "nothing to wait for");
    }

    #[tokio::test(start_paused = true)]
    async fn settle_with_require_change_probes_even_when_the_accepted_value_is_done() {
        let (calls, read) = scripted(values(&[
            "running".into(),
            "stopping".into(),
            "running".into(),
        ]));
        let completion = running_completion(read).require_change();
        let (value, next, error) = printed(waiter(true).settle(probe("running"), completion).await);
        assert_eq!(value, probe("running"));
        assert!(next.is_none() && error.is_none());
        assert_eq!(calls.get(), 3);
    }

    #[tokio::test(start_paused = true)]
    async fn a_timed_out_settle_prints_the_accepted_value_with_next_then_times_out() {
        let (_, read) = scripted(values(&["starting".into()]));
        let waiter = Waiter::new(true, WaitTimeout::Requested(Duration::from_secs(3)), true);
        let completion = running_completion(read);
        let expected = completion.next.clone();
        let (value, next, error) = printed(waiter.settle(probe("provisioning"), completion).await);
        assert_eq!(value, probe("provisioning"), "the accepted value");
        assert_eq!(next, Some(expected));
        let error = error.expect("a timeout");
        assert_eq!(error.failure.unwrap().kind, FailureKind::Timeout);
        assert_eq!(error.code(), CloudErrorCode::Timeout);
        assert!(error.message.contains("res-1"), "{error}");
        assert!(error.message.contains("thing get --thing res-1"), "{error}");
    }

    #[tokio::test(start_paused = true)]
    async fn a_fail_on_state_prints_the_accepted_value_then_fails_with_operation_failed() {
        let (_, read) = scripted(values(&["starting".into(), "failed".into()]));
        let completion = running_completion(read);
        let (value, next, error) =
            printed(waiter(true).settle(probe("starting"), completion).await);
        assert_eq!(value, probe("starting"));
        assert!(next.is_some());
        let error = error.expect("a failure");
        assert_eq!(error.code(), CloudErrorCode::OperationFailed);
        assert!(error.message.contains("failed"), "{error}");
    }

    #[tokio::test(start_paused = true)]
    async fn a_fatal_probe_error_still_prints_the_accepted_value() {
        fn auth() -> CloudError {
            CloudError::auth("token expired")
        }
        let (_, read) = scripted(vec![Read::Error(auth)]);
        let (value, next, error) = printed(
            waiter(true)
                .settle(probe("starting"), running_completion(read))
                .await,
        );
        assert_eq!(value, probe("starting"));
        assert!(next.is_some());
        assert_eq!(error.unwrap().code(), CloudErrorCode::AuthRequired);
    }

    #[tokio::test(start_paused = true)]
    async fn the_until_error_code_completes_before_the_error_is_classified() {
        // A delete: the probe type is not the accepted one, and no final value.
        let (calls, read) = scripted(vec![
            Read::Value(probe("terminating")),
            Read::Error(not_found),
        ]);
        let next = NextStep::poll(&["thing", "get", "--thing", "res-1"], "org-1", "state")
            .until_error_code(CloudErrorCode::ResourceNotFound)
            .every(1);
        let completion = Completion::new(subject(), next, read);
        let mut merged = false;
        let (value, next, error) = printed(
            waiter(true)
                .settle_with("deleted", completion, |_, _: Probe| merged = true)
                .await,
        );
        assert_eq!(value, "deleted", "a delete keeps its response");
        assert!(next.is_none() && error.is_none());
        assert!(!merged, "nothing to merge from a resource that is gone");
        assert_eq!(calls.get(), 2);

        // Without the code in the spec, not-found is an ordinary failure.
        let (_, read) = scripted(vec![Read::Error(not_found)]);
        let error = waiter(true).run(running_completion(read)).await.err();
        assert_eq!(error.unwrap().code(), CloudErrorCode::ResourceNotFound);
    }

    #[tokio::test(start_paused = true)]
    async fn settle_with_completes_at_once_when_the_accepted_value_is_done() {
        #[derive(Serialize, Debug, PartialEq)]
        struct Created {
            service: Probe,
            password: &'static str,
        }
        let (calls, read) = scripted(vec![Read::Error(not_found)]);
        let completion = running_completion(read).accepted_field("service.state");
        let accepted = Created {
            service: probe("running"),
            password: "one-time-secret",
        };
        let mut merged = false;
        let (value, next, error) = printed(
            waiter(true)
                .settle_with(accepted, completion, |_, _: Probe| merged = true)
                .await,
        );
        assert_eq!(
            value,
            Created {
                service: probe("running"),
                password: "one-time-secret",
            }
        );
        assert!(next.is_none() && error.is_none());
        assert!(!merged);
        assert_eq!(calls.get(), 0, "nothing to wait for");
    }

    #[tokio::test(start_paused = true)]
    async fn settle_with_merges_the_final_probe_into_the_accepted_value() {
        let (_, read) = scripted(values(&["provisioning".into(), "running".into()]));
        let accepted = (None::<Probe>, "one-time-secret");
        let (value, next, error) = printed(
            waiter(true)
                .settle_with(accepted, running_completion(read), |accepted, polled| {
                    accepted.0 = Some(polled)
                })
                .await,
        );
        assert_eq!(value, (Some(probe("running")), "one-time-secret"));
        assert!(next.is_none() && error.is_none());
    }

    #[tokio::test(start_paused = true)]
    async fn phases_of_one_waiter_share_one_deadline() {
        let waiter = Waiter::new(true, WaitTimeout::Requested(Duration::from_secs(10)), true);
        let started = Instant::now();
        // The first phase takes 6 s.
        let (_, read) = scripted(values(&[
            "a".into(),
            "a".into(),
            "a".into(),
            "a".into(),
            "a".into(),
            "running".into(),
        ]));
        waiter.run(running_completion(read)).await.unwrap();
        assert_eq!(started.elapsed(), Duration::from_secs(6));
        // The second phase gets the 4 s left, not a fresh 10 s.
        let (_, read) = scripted(values(&["starting".into()]));
        let error = waiter.run(running_completion(read)).await.unwrap_err();
        assert_eq!(error.code(), CloudErrorCode::Timeout);
        assert_eq!(started.elapsed(), Duration::from_secs(10));
        // A wait_for phase reads the same deadline.
        assert_eq!(waiter.deadline().remaining(), Duration::ZERO);
    }

    #[test]
    fn json_progress_starts_with_the_resource_and_the_poll_then_one_event_per_change() {
        let subject = subject();
        let next = next(&["running".into()], &[]);
        let mut progress = Progress::new(true, false, &subject, &next);
        let start: Value =
            serde_json::from_str(&progress.start_line(Duration::from_secs(600))).unwrap();
        assert_eq!(start["event"], "wait_start");
        assert_eq!(start["resource"], "thing");
        assert_eq!(start["id"], "res-1");
        assert_eq!(start["operation"], "start");
        assert_eq!(start["timeout_seconds"], 600);
        assert_eq!(start["next"], serde_json::to_value(&next).unwrap());

        let lines: Vec<String> = ["starting", "starting", "running"]
            .into_iter()
            .filter_map(|state| progress.state_line(state, None))
            .collect();
        assert_eq!(lines.len(), 2, "repeats are dropped: {lines:?}");
        let events: Vec<Value> = lines
            .iter()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        for (event, state) in events.iter().zip(["starting", "running"]) {
            assert_eq!(event["event"], "wait_state");
            assert_eq!(event["id"], "res-1");
            assert_eq!(event["state"], state);
            assert!(event["elapsed_seconds"].is_u64());
            assert!(event.get("note").is_none());
        }
        let noted: Value = serde_json::from_str(
            &progress
                .state_line("PendingAcceptance", Some("waiting"))
                .unwrap(),
        )
        .unwrap();
        assert_eq!(noted["note"], "waiting");
    }

    #[test]
    fn human_progress_names_the_change_and_the_poll_then_one_line_per_change() {
        let subject = subject();
        let next = next(&["running".into()], &[]);
        let mut progress = Progress::new(false, false, &subject, &next);
        let header = progress.start_line(Duration::from_secs(600));
        assert!(header.contains("the start of thing res-1"), "{header}");
        assert!(header.contains(&next.command), "{header}");
        assert!(header.contains("600"), "{header}");
        assert!(serde_json::from_str::<Value>(&header).is_err());
        let lines: Vec<String> = ["starting", "starting", "running"]
            .into_iter()
            .filter_map(|state| progress.state_line(state, None))
            .collect();
        assert_eq!(lines.len(), 2);
        assert!(lines[0].contains("starting") && lines[1].contains("running"));
        let noted = progress
            .state_line("PendingAcceptance", Some("waiting on the owner"))
            .unwrap();
        assert!(noted.contains("waiting on the owner"), "{noted}");
    }
}
