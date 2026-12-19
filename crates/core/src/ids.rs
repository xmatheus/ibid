use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::{NoContext, Timestamp, Uuid};

macro_rules! id {
    ($name:ident) => {
        #[derive(
            Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize,
        )]
        pub struct $name(pub Uuid);

        impl $name {
            /// UUIDv7 do instante dado: ids ordenam pelo tempo.
            pub fn new(at: DateTime<Utc>) -> Self {
                let secs = at.timestamp().max(0) as u64;
                Self(Uuid::new_v7(Timestamp::from_unix(
                    NoContext,
                    secs,
                    at.timestamp_subsec_nanos(),
                )))
            }

            /// O instante guardado no UUIDv7 (precisão de milissegundo).
            pub fn at(&self) -> DateTime<Utc> {
                let b = self.0.as_bytes();
                let ms = b[..6]
                    .iter()
                    .fold(0i64, |acc, &x| (acc << 8) | i64::from(x));
                DateTime::from_timestamp_millis(ms).unwrap_or_default()
            }
        }
    };
}

id!(MessageId);
id!(ClaimId);
id!(EntityId);
id!(RelationId);
id!(RetractionId);
id!(QuestionId);
id!(DeviceId);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn at_reads_the_instant_back_to_the_millisecond() {
        let t = DateTime::parse_from_rfc3339("2026-12-18T14:02:03.456789Z")
            .unwrap()
            .to_utc();
        let ms = DateTime::parse_from_rfc3339("2026-12-18T14:02:03.456Z")
            .unwrap()
            .to_utc();
        assert_eq!(ClaimId::new(t).at(), ms);
        assert_eq!(QuestionId::new(t).at(), ms);
    }
}
