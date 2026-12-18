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
