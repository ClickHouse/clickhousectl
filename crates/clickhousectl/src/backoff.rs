//! The CLI's one exponential backoff.
//!
//! Every retry loop (Cloud waits, Query API readiness, key propagation,
//! artifact downloads) takes its delays from [`Backoff`], so doubling, the cap,
//! jitter and the deadline clamp are written once.
// Jitter and reset arrive with the Cloud wait loop.
#![allow(dead_code)]

use std::time::Duration;
use tokio::time::Instant;

/// Delays that double from `base` up to `cap`, optionally jittered, and never
/// run past an optional deadline.
///
/// Time is `tokio::time`, so tests can drive it with a paused clock.
#[derive(Debug, Clone)]
pub struct Backoff {
    base: Duration,
    cap: Duration,
    /// Fraction in `[0, 1]` of each delay that may be taken off at random.
    jitter: f64,
    deadline: Option<Instant>,
    next: Duration,
}

impl Backoff {
    /// Starts at `base` and doubles to at most `cap`, with no jitter and no deadline.
    pub fn new(base: Duration, cap: Duration) -> Self {
        let cap = cap.max(base);
        Self {
            base,
            cap,
            jitter: 0.0,
            deadline: None,
            next: base,
        }
    }

    /// Shortens each delay by a random amount of up to `fraction` of it, so
    /// callers sharing a rate limit stop retrying in step. Delays never grow
    /// past the un-jittered value, so the cap stays an upper bound.
    pub fn with_jitter(mut self, fraction: f64) -> Self {
        self.jitter = if fraction.is_finite() {
            fraction.clamp(0.0, 1.0)
        } else {
            0.0
        };
        self
    }

    /// No delay this backoff hands out runs past `deadline`.
    pub fn with_deadline(mut self, deadline: Instant) -> Self {
        self.deadline = Some(deadline);
        self
    }

    /// Time left before the deadline; [`Duration::MAX`] without one.
    pub fn remaining(&self) -> Duration {
        self.deadline.map_or(Duration::MAX, |deadline| {
            deadline.saturating_duration_since(Instant::now())
        })
    }

    /// Whether the deadline has passed.
    pub fn expired(&self) -> bool {
        self.remaining().is_zero()
    }

    /// The next exponential delay, jittered and clamped to the deadline; the
    /// one after it doubles, up to the cap.
    pub fn next_delay(&mut self) -> Duration {
        let delay = self.advance();
        self.clamp(delay)
    }

    /// The next exponential delay, but at least `floor` (a server's
    /// `Retry-After`), still within the cap and the deadline.
    pub fn next_delay_at_least(&mut self, floor: Option<Duration>) -> Duration {
        let delay = self.advance().max(floor.unwrap_or_default()).min(self.cap);
        self.clamp(delay)
    }

    /// `requested` (a server's `Retry-After`) in place of the exponential
    /// delay, bounded only by the deadline; without it, [`Self::next_delay`].
    /// Either way the exponential step advances.
    pub fn next_delay_or(&mut self, requested: Option<Duration>) -> Duration {
        let exponential = self.advance();
        self.clamp(requested.unwrap_or(exponential))
    }

    /// Back to `base`, after an attempt that succeeded.
    pub fn reset(&mut self) {
        self.next = self.base;
    }

    fn advance(&mut self) -> Duration {
        let delay = jittered(self.next, self.jitter, rand::random::<f64>());
        self.next = self.next.saturating_mul(2).min(self.cap);
        delay
    }

    fn clamp(&self, delay: Duration) -> Duration {
        delay.min(self.remaining())
    }
}

/// `delay` shortened by `sample * fraction` of itself; `sample` is in `[0, 1)`.
fn jittered(delay: Duration, fraction: f64, sample: f64) -> Duration {
    if fraction <= 0.0 {
        return delay;
    }
    delay.mul_f64(1.0 - fraction * sample.clamp(0.0, 1.0))
}

#[cfg(test)]
mod tests {
    use super::{Backoff, jittered};
    use std::time::Duration;
    use tokio::time::Instant;

    fn ms(value: u64) -> Duration {
        Duration::from_millis(value)
    }

    #[test]
    fn delays_double_from_the_base_up_to_the_cap() {
        let mut backoff = Backoff::new(ms(100), ms(500));
        let delays: Vec<_> = (0..6).map(|_| backoff.next_delay()).collect();
        assert_eq!(
            delays,
            [ms(100), ms(200), ms(400), ms(500), ms(500), ms(500)]
        );
    }

    #[test]
    fn a_cap_below_the_base_keeps_the_base() {
        let mut backoff = Backoff::new(ms(100), ms(10));
        assert_eq!(backoff.next_delay(), ms(100));
        assert_eq!(backoff.next_delay(), ms(100));
    }

    #[test]
    fn reset_returns_to_the_base() {
        let mut backoff = Backoff::new(ms(100), ms(1_000));
        backoff.next_delay();
        backoff.next_delay();
        backoff.reset();
        assert_eq!(backoff.next_delay(), ms(100));
    }

    #[test]
    fn jitter_only_shortens_a_delay_and_by_at_most_its_fraction() {
        let delay = ms(1_000);
        assert_eq!(jittered(delay, 0.0, 0.99), delay);
        assert_eq!(jittered(delay, 0.25, 0.0), delay);
        assert_eq!(jittered(delay, 0.25, 0.5), ms(875));
        assert_eq!(jittered(delay, 0.25, 1.0), ms(750));

        let mut backoff = Backoff::new(ms(1_000), ms(8_000)).with_jitter(0.25);
        for exponential in [1_000, 2_000, 4_000, 8_000, 8_000] {
            let delay = backoff.next_delay();
            assert!(
                (ms(exponential * 3 / 4)..=ms(exponential)).contains(&delay),
                "{delay:?} outside 75-100% of {exponential} ms"
            );
        }
    }

    #[test]
    fn out_of_range_jitter_is_clamped() {
        let mut none = Backoff::new(ms(100), ms(100)).with_jitter(f64::NAN);
        assert_eq!(none.next_delay(), ms(100));
        let mut full = Backoff::new(ms(100), ms(100)).with_jitter(7.0);
        assert!(full.next_delay() <= ms(100));
    }

    #[test]
    fn a_floor_raises_the_delay_but_stays_within_the_cap() {
        let mut backoff = Backoff::new(ms(100), ms(1_000));
        assert_eq!(backoff.next_delay_at_least(Some(ms(300))), ms(300));
        assert_eq!(backoff.next_delay_at_least(None), ms(200));
        assert_eq!(backoff.next_delay_at_least(Some(ms(5_000))), ms(1_000));
    }

    #[test]
    fn a_requested_delay_replaces_the_exponential_one_and_may_exceed_the_cap() {
        let mut backoff = Backoff::new(ms(100), ms(1_000));
        assert_eq!(backoff.next_delay_or(Some(ms(5_000))), ms(5_000));
        assert_eq!(backoff.next_delay_or(Some(ms(10))), ms(10));
        // The exponential step still advanced twice.
        assert_eq!(backoff.next_delay_or(None), ms(400));
    }

    #[tokio::test(start_paused = true)]
    async fn no_delay_runs_past_the_deadline() {
        let mut backoff = Backoff::new(ms(100), ms(10_000)).with_deadline(Instant::now() + ms(250));
        assert_eq!(backoff.next_delay(), ms(100));
        tokio::time::advance(ms(100)).await;
        assert_eq!(backoff.remaining(), ms(150));
        assert_eq!(
            backoff.next_delay(),
            ms(150),
            "200 ms clamped to the deadline"
        );
        assert_eq!(backoff.next_delay_or(Some(ms(60_000))), ms(150));
        assert_eq!(backoff.next_delay_at_least(Some(ms(60_000))), ms(150));
        tokio::time::advance(ms(150)).await;
        assert!(backoff.expired());
        assert_eq!(backoff.next_delay(), Duration::ZERO);
    }

    #[test]
    fn without_a_deadline_nothing_expires() {
        let backoff = Backoff::new(ms(1), ms(1));
        assert_eq!(backoff.remaining(), Duration::MAX);
        assert!(!backoff.expired());
    }
}
