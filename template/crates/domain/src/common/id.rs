use time::OffsetDateTime;
use uuid::{NoContext, Timestamp, Uuid};

/// New time-ordered id (UUID v7) for something created at `now` (from the injected clock).
/// Time-ordered ids keep B-tree indexes compact; never use random v4 ids (clippy.toml).
#[must_use]
pub fn new_id(now: OffsetDateTime) -> Uuid {
    let seconds = u64::try_from(now.unix_timestamp()).unwrap_or_default();
    Uuid::new_v7(Timestamp::from_unix(NoContext, seconds, now.nanosecond()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_version_7_and_ordered_by_time() {
        let earlier = OffsetDateTime::from_unix_timestamp(1_768_471_200).unwrap();
        let later = OffsetDateTime::from_unix_timestamp(1_768_471_201).unwrap();

        let first = new_id(earlier);
        let second = new_id(later);

        assert_eq!(first.get_version_num(), 7);
        assert!(first < second);
    }
}
