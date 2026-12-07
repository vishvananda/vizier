//! A fixture writes seed facts directly rather than committing setup events.
//! Reserve a fresh transaction time after every imported history anchor.
#![forbid(clippy::wildcard_enum_match_arm)]
use crate::ComplianceError;
use vizier_magic::state::{MagicStateRecord, ObjectRole, Timestamp};

pub(super) fn reserve_seeded_time(record: &mut MagicStateRecord) -> Result<(), ComplianceError> {
    let mut latest = Timestamp(0);
    for (_, object) in record.objects().iter() {
        latest = latest
            .max(object.created_at)
            .max(object.entered_location_at);
        match &object.role {
            ObjectRole::Permanent(permanent) => {
                latest = latest
                    .max(permanent.controlled_since)
                    .max(permanent.battlefield_timestamp)
                    .max(permanent.tap_state_epoch);
            }
            ObjectRole::ZoneCard
            | ObjectRole::Spell(_)
            | ObjectRole::StackAbility(_)
            | ObjectRole::InherentAbility(_)
            | ObjectRole::Emblem { .. } => {}
        }
    }
    for (_, game) in record.instances.iter() {
        for (_, flow) in game.flows.iter() {
            latest = latest.max(flow.turn.started_at);
            for time in flow
                .turn
                .player_turn_starts
                .values()
                .chain(flow.turn.player_upkeep_starts.values())
                .chain(flow.turn.previous_player_upkeep_starts.values())
            {
                latest = latest.max(*time);
            }
        }
    }
    let reserved = latest
        .0
        .checked_add(1)
        .ok_or_else(|| ComplianceError::invalid("fixture timestamp exhausted"))?;
    record.next_timestamp = Timestamp(record.next_timestamp.0.max(reserved));
    Ok(())
}
