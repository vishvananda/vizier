use vizier_core::{CheckedI64, ObjectId, PlayerId};

use crate::state::{MagicState, ObjectRole, RegionScope, ZoneKind};

use super::CharacteristicError;

pub(super) fn count(
    state: &MagicState,
    source: ObjectId,
    source_player: Option<PlayerId>,
) -> Result<CheckedI64, CharacteristicError> {
    let source_game = state
        .objects()
        .get(source)
        .ok_or(CharacteristicError::UnknownObject)?
        .game;
    let source_player = source_player.ok_or(CharacteristicError::UnknownEffectSelector)?;
    let game = state
        .instances
        .get(source_game)
        .ok_or(CharacteristicError::UnknownObject)?;
    let mut count = 0_usize;
    for (_, candidate) in state.objects().iter() {
        if candidate.game != source_game || !matches!(candidate.role, ObjectRole::ZoneCard) {
            continue;
        }
        let region = game
            .regions
            .get(candidate.location.region)
            .ok_or(CharacteristicError::UnknownObject)?;
        if region.kind == ZoneKind::Hand && region.scope == RegionScope::Player(source_player) {
            count = count
                .checked_add(1)
                .ok_or(CharacteristicError::NumericOverflow)?;
        }
    }
    i64::try_from(count)
        .map(CheckedI64::new)
        .map_err(|_| CharacteristicError::NumericOverflow)
}
