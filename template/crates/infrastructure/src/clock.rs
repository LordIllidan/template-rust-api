use application::abstractions::Clock;
use time::OffsetDateTime;

/// The production clock: the only place that reads the system time.
pub(crate) struct SystemClock;

impl Clock for SystemClock {
    #[expect(
        clippy::disallowed_methods,
        reason = "the single adapter that reads the system clock; everything else injects Clock"
    )]
    fn now(&self) -> OffsetDateTime {
        OffsetDateTime::now_utc()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn returns_utc_now() {
        let now = SystemClock.now();

        assert!(now.unix_timestamp() > 1_700_000_000);
    }
}
