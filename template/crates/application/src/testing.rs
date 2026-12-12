//! Test doubles shared by the use case tests. Prefer fakes over mocks: tests assert state, not calls.

use std::sync::atomic::{AtomicI64, Ordering};

use time::{Duration, OffsetDateTime};

use crate::abstractions::Clock;

/// Clock that only moves when the test says so.
pub struct FakeClock {
    micros: AtomicI64,
}

impl FakeClock {
    pub fn new() -> Self {
        // 2026-01-15T10:00:00Z
        Self {
            micros: AtomicI64::new(1_768_471_200_000_000),
        }
    }

    pub fn advance(&self, by: Duration) {
        self.micros.fetch_add(
            i64::try_from(by.whole_microseconds()).unwrap(),
            Ordering::SeqCst,
        );
    }
}

impl Clock for FakeClock {
    fn now(&self) -> OffsetDateTime {
        let micros = i128::from(self.micros.load(Ordering::SeqCst));
        OffsetDateTime::from_unix_timestamp_nanos(micros * 1_000).unwrap()
    }
}
