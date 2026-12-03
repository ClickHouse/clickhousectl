//! The one wait engine for Cloud commands: probe a resource until it reaches a
//! state, within one deadline.
//!
//! A probe that fails transiently does not end the wait. What a failed probe
//! means is read from [`CloudError::failure`] only, never from message text
//! (#450):
//!
//! - rate limited (429): keep waiting, sleeping for the response's
//!   `Retry-After` when it has one and backing off otherwise, until the deadline;
//! - transport failure, timeout (including 408/504) or 5xx: keep waiting and
//!   back off, but give up with that probe's error after
//!   [`MAX_TRANSIENT_FAILURES`] in a row, so an outage is reported;
//! - anything else: fail at once with the probe's error.
//!
//! Back-off delays double from the poll interval to [`BACKOFF_CAP`] with
//! jitter, return to the poll interval after a probe that succeeds, and never
//! run past the deadline. The poll interval and the timeout are resolved here
//! from the hidden `crate::timing` overrides, not by each caller.

use crate::backoff::Backoff;
use crate::cloud::client::{CloudError, Result as CloudResult};
use crate::cloud::output::{CloudErrorCode, CloudErrorDetail};
use crate::failure::{ApiFailure, FailureKind};
use std::time::Duration;
use tokio::time::Instant;

/// Gap between probes; `CHCTL_WAIT_POLL_INTERVAL_MS` replaces it under test.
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

/// What a successful probe says about the wait.
pub(super) enum Outcome {
    Done,
    Pending(String),
    Failed(String, CloudErrorCode),
}

/// How long a wait may run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum WaitTimeout {
    /// A bound fixed in code; `CHCTL_WAIT_TIMEOUT_MS` replaces it under test.
    Default(Duration),
    /// A bound the user gave on the command line; used as given.
    Requested(Duration),
}

impl WaitTimeout {
    /// The bound this wait runs to.
    pub(super) fn resolve(self) -> Duration {
        match self {
            Self::Default(default) => {
                crate::timing::duration_override(crate::timing::WAIT_TIMEOUT_ENV, default)
            }
            Self::Requested(requested) => requested,
        }
    }
}

pub(super) struct Wait<'a> {
    /// Names the change waited on, e.g. "the stop of service <ID>".
    pub what: &'a str,
    pub timeout: WaitTimeout,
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

/// The resolved timing of one wait.
#[derive(Debug, Clone, Copy)]
struct Pace {
    interval: Duration,
    timeout: Duration,
    cap: Duration,
    jitter: f64,
}

impl Pace {
    fn resolve(timeout: WaitTimeout) -> Self {
        let interval =
            crate::timing::duration_override(crate::timing::WAIT_POLL_INTERVAL_ENV, POLL_INTERVAL);
        Self::new(interval, timeout.resolve(), BACKOFF_JITTER)
    }

    fn new(interval: Duration, timeout: Duration, jitter: f64) -> Self {
        Self {
            interval,
            timeout,
            cap: interval
                .saturating_mul(BACKOFF_CAP_INTERVALS)
                .min(BACKOFF_CAP),
            jitter,
        }
    }
}

/// Probes with `fetch` until `classify` reports done or failed, or the wait
/// times out. `observe` sees every probe that returned a value.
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
    run(
        Pace::resolve(wait.timeout),
        wait,
        fetch,
        classify,
        observe,
        crate::failure::note_retry,
    )
    .await
}

async fn run<T, Fut, F, C, O, R>(
    pace: Pace,
    wait: Wait<'_>,
    mut fetch: F,
    classify: C,
    mut observe: O,
    mut note_retry: R,
) -> CloudResult<T>
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = CloudResult<T>>,
    C: Fn(&T) -> CloudResult<Outcome>,
    O: FnMut(&T, &Outcome),
    R: FnMut(),
{
    let started = Instant::now();
    let deadline = started
        .checked_add(pace.timeout)
        .unwrap_or_else(|| started + Duration::from_secs(100 * 365 * 24 * 60 * 60));
    let mut backoff = Backoff::new(pace.interval, pace.cap)
        .with_jitter(pace.jitter)
        .with_deadline(deadline);
    let timed_out = |last_state: Option<&str>, stall: Option<Stall>| {
        timeout_error(wait.what, pace.timeout, last_state, stall, wait.hint)
    };
    if wait.settle_first {
        tokio::time::sleep(pace.interval.min(pace.timeout)).await;
    }
    let mut last_state: Option<String> = None;
    let mut transient_failures = 0;
    loop {
        match fetch().await {
            Ok(value) => {
                backoff.reset();
                transient_failures = 0;
                let outcome = classify(&value)?;
                observe(&value, &outcome);
                match outcome {
                    Outcome::Done => return Ok(value),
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
            // A probe error that completes the wait (a deleted resource is
            // gone) would be decided here, before the error is classified.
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
    async fn run_steps(steps: &[Step], pace: Pace, settle_first: bool) -> Run {
        let probes = RefCell::new(Vec::new());
        let mut observed = 0;
        let mut retries = 0;
        let started = Instant::now();
        let result = run(
            pace,
            Wait {
                what: WHAT,
                timeout: WaitTimeout::Requested(pace.timeout),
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
            || retries += 1,
        )
        .await;
        Run {
            result,
            probes: probes.into_inner(),
            observed,
            retries,
        }
    }

    /// 1 s polls, no jitter, a long deadline.
    fn steady() -> Pace {
        Pace::new(ms(1_000), Duration::from_secs(600), 0.0)
    }

    fn at(values: &[u64]) -> Vec<Duration> {
        values.iter().copied().map(ms).collect()
    }

    #[tokio::test(start_paused = true)]
    async fn wait_for_returns_the_value_that_finished_it() {
        let run = run_steps(
            &[State("stopping"), State("stopping"), State("done")],
            steady(),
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
        let run = run_steps(&[State("done")], steady(), true).await;
        assert_eq!(run.probes, at(&[1_000]));
    }

    #[tokio::test(start_paused = true)]
    async fn wait_for_stops_at_a_failed_state_with_its_code() {
        let run = run_steps(&[State("stopping"), State("failed")], steady(), false).await;
        let error = run.result.unwrap_err();
        assert_eq!(run.probes.len(), 2);
        assert!(error.message.starts_with(WHAT), "{error}");
        assert_eq!(error.details.unwrap().code, CloudErrorCode::Other);
    }

    #[tokio::test(start_paused = true)]
    async fn wait_for_times_out_naming_the_last_state_and_the_hint() {
        let pace = Pace::new(Duration::ZERO, Duration::ZERO, 0.0);
        let run = run_steps(&[State("starting"), State("stopping")], pace, false).await;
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

    #[tokio::test(start_paused = true)]
    async fn a_rate_limited_probe_waits_for_retry_after_and_keeps_waiting() {
        let run = run_steps(
            &[
                State("stopping"),
                Fail(FailureKind::RateLimited, Some(ms(7_000))),
                State("done"),
            ],
            steady(),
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
            false,
        )
        .await;
        assert_eq!(run.probes, at(&[0, 1_000]));
    }

    #[tokio::test(start_paused = true)]
    async fn rate_limits_without_retry_after_back_off_with_no_failure_cap() {
        let mut steps = vec![Fail(FailureKind::RateLimited, None); 8];
        steps.push(State("done"));
        let run = run_steps(&steps, steady(), false).await;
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
        assert_eq!(Pace::new(ms(5_000), Duration::ZERO, 0.0).cap, BACKOFF_CAP);
        assert_eq!(Pace::new(ms(100), Duration::ZERO, 0.0).cap, ms(1_200));
        assert_eq!(Pace::new(ms(30_000), Duration::ZERO, 0.0).cap, BACKOFF_CAP);
    }

    #[tokio::test(start_paused = true)]
    async fn back_off_is_jittered_within_its_bounds() {
        let pace = Pace::new(ms(1_000), Duration::from_secs(600), BACKOFF_JITTER);
        let mut steps = vec![Fail(FailureKind::RateLimited, None); 4];
        steps.push(State("done"));
        let run = run_steps(&steps, pace, false).await;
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
        let pace = Pace::new(ms(1_000), ms(10_000), 0.0);
        let run = run_steps(
            &[
                State("stopping"),
                Fail(FailureKind::RateLimited, Some(Duration::from_secs(3_600))),
            ],
            pace,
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
                pace.timeout,
                Some("stopping"),
                Some(Stall::RateLimited),
                HINT
            )
            .message
        );
        assert_ne!(
            error.message,
            wait_timeout_error(WHAT, pace.timeout, "stopping", HINT).message,
            "the timeout says the checks were rate limited"
        );
        assert!(error.message.contains("stopping"), "{error}");
    }

    #[tokio::test(start_paused = true)]
    async fn a_timeout_while_probes_fail_says_so() {
        let pace = Pace::new(ms(1_000), ms(2_500), 0.0);
        let run = run_steps(&[Fail(FailureKind::Http5xx, None)], pace, false).await;
        let error = run.result.unwrap_err();
        assert_eq!(run.probes, at(&[0, 1_000, 2_500]));
        assert_eq!(error.failure.unwrap().kind, FailureKind::Timeout);
        assert_eq!(
            error.message,
            timeout_error(WHAT, pace.timeout, None, Some(Stall::Failing), HINT).message
        );
    }

    #[tokio::test(start_paused = true)]
    async fn five_transient_failures_in_a_row_report_the_last_one() {
        for kind in [
            FailureKind::Transport,
            FailureKind::Timeout,
            FailureKind::Http5xx,
        ] {
            let run = run_steps(&[State("stopping"), Fail(kind, None)], steady(), false).await;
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
        let run = run_steps(&steps, steady(), false).await;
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
            let run = run_steps(&[Fail(kind, None)], steady(), false).await;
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
}
