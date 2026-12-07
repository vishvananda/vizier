use super::{WireError, WireErrorKind};
use vizier_magic::state::DayNight;

pub(super) fn encode(value: DayNight) -> i32 {
    match value {
        DayNight::Neither => 0,
        DayNight::Day => 1,
        DayNight::Night => 2,
    }
}

pub(super) fn decode(value: i32) -> Result<DayNight, WireError> {
    match value {
        0 => Ok(DayNight::Neither),
        1 => Ok(DayNight::Day),
        2 => Ok(DayNight::Night),
        _ => Err(WireError::new(WireErrorKind::UnknownEnum, "day_night")),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use vizier_core::{DeterministicRng, MatchId, PlayerId};
    use vizier_magic::state::{MagicEventKind, MagicState};

    pub(crate) fn assertions() {
        let match_id = MatchId([41; 16]);
        let rng = DeterministicRng::new(match_id, [2; 32], 3).snapshot();
        let mut record = MagicState::new_two_player(match_id, [PlayerId(1), PlayerId(2)], rng)
            .unwrap()
            .serialization_record();
        let mut hashes = Vec::new();
        for designation in [DayNight::Neither, DayNight::Day, DayNight::Night] {
            record
                .instances
                .get_mut(record.root_game)
                .unwrap()
                .day_night = designation;
            let state = MagicState::from_serialization_record(record.clone());
            let bytes = super::super::encode_snapshot_bytes(&state);
            let restored = super::super::state::decode_snapshot_bytes_unchecked(&bytes).unwrap();
            assert_eq!(
                state.serialization_record(),
                restored.serialization_record()
            );
            assert_eq!(state.canonical_hash(), restored.canonical_hash());
            hashes.push(state.canonical_hash());
            let event = MagicEventKind::DayNightChanged {
                game: record.root_game,
                before: designation,
                after: DayNight::Night,
            };
            let encoded = super::super::event::encode_event_kind(&event);
            assert_eq!(
                event,
                super::super::event::decode_event_kind(encoded, match_id).unwrap()
            );
        }
        assert_ne!(hashes[0], hashes[1]);
        assert_ne!(hashes[0], hashes[2]);
        assert_ne!(hashes[1], hashes[2]);
        assert!(decode(-1).is_err());
        assert!(decode(3).is_err());
    }
}
