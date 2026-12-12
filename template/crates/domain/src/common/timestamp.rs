use time::{OffsetDateTime, UtcOffset};

/// Timestamps are stored with microsecond precision (PostgreSQL). Normalize every time value that
/// enters an entity, so what the API returns right after a write equals what a later read returns.
#[must_use]
pub fn normalize(value: OffsetDateTime) -> OffsetDateTime {
    let utc = value.to_offset(UtcOffset::UTC);
    utc.replace_nanosecond(utc.nanosecond() / 1_000 * 1_000)
        .unwrap_or(utc)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn truncates_to_microseconds_in_utc() {
        let value = OffsetDateTime::from_unix_timestamp_nanos(1_768_471_200_123_456_789)
            .unwrap()
            .to_offset(UtcOffset::from_hms(2, 0, 0).unwrap());

        let normalized = normalize(value);

        assert_eq!(normalized.nanosecond(), 123_456_000);
        assert_eq!(normalized.offset(), UtcOffset::UTC);
        assert_eq!(normalized.unix_timestamp(), value.unix_timestamp());
    }
}
