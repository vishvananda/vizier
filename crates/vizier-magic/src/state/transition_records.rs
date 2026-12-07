//! Magic vocabulary hooks for the common record lifecycle planner.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::{MagicState, ObjectId, RecordOwner, ZoneChangeError, ZoneTransition};
use crate::state::{ExtensionRecord, RecordRetention, RecordStatus};
use vizier_engine::record_lifecycle::{Origin, ZoneRecordRules};

pub(super) struct RecordRules<'a>(pub &'a MagicState);
impl ZoneRecordRules for RecordRules<'_> {
    type Record = ExtensionRecord;
    type Transition = ZoneTransition;
    type Error = ZoneChangeError;

    fn origin(&self, record: &ExtensionRecord) -> Origin {
        let object = match record.owner {
            RecordOwner::Object(object) => Some(object),
            RecordOwner::Game(_)
            | RecordOwner::Flow { .. }
            | RecordOwner::Player { .. }
            | RecordOwner::Team { .. }
            | RecordOwner::Region { .. }
            | RecordOwner::RegionContainer { .. }
            | RecordOwner::Component(_)
            | RecordOwner::OwnerBinding(_)
            | RecordOwner::Effect(_)
            | RecordOwner::Relation(_) => None,
        };
        Origin {
            object,
            game: record.game,
            live: match record.status {
                RecordStatus::Live => true,
                RecordStatus::Tombstone { .. } => false,
            },
        }
    }
    fn rebind_values(&self, record: &mut ExtensionRecord, transition: &ZoneTransition) {
        super::update_record_reference_values(
            record,
            transition.old_object,
            transition.last_known.id,
        );
    }
    fn follows(&self, record: &ExtensionRecord) -> Result<bool, ZoneChangeError> {
        let retention = self
            .0
            .record_schemas
            .get(&record.schema)
            .ok_or(ZoneChangeError::UnknownRecord)?
            .retention;
        Ok(match retention {
            RecordRetention::FollowObjectZoneChange => true,
            RecordRetention::OwnerLifetime | RecordRetention::TombstoneWithOwner => false,
        })
    }
    fn migrate_owner(
        &self,
        record: &mut ExtensionRecord,
        successor: Option<ObjectId>,
        transition: &ZoneTransition,
    ) {
        if let Some(successor) = successor {
            record.owner = RecordOwner::Object(successor);
        } else {
            record.status = RecordStatus::Tombstone {
                removed_at: transition.last_known.observed_at,
            };
        }
    }
}
