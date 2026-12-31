use vizier_content_magic::CounterKind;
use vizier_core::{CheckedI64, ObjectId};

use super::{
    CharacteristicError, CurrentCharacteristics, MagicState, PowerToughnessDelta,
    apply_scaled_delta,
};

pub(super) fn apply(
    state: &MagicState,
    current: &mut CurrentCharacteristics,
    source: ObjectId,
    counter: CounterKind,
    power: i64,
    toughness: i64,
) -> Result<bool, CharacteristicError> {
    // The count also depends on which players are still opponents.
    crate::state::note_read(crate::state::MemoReads::PLAYER_STATE);
    let source_game = state
        .objects()
        .get(source)
        .ok_or(CharacteristicError::UnknownObject)?
        .game;
    let game = state
        .instances
        .get(source_game)
        .ok_or(CharacteristicError::UnknownObject)?;
    let controller = current
        .controller
        .ok_or(CharacteristicError::UnknownEffectSelector)?;
    let kind = crate::counter_kind::kind_id(counter);
    let mut count = CheckedI64::ZERO;
    for (player, record) in &game.players {
        if !crate::state::players_are_opponents(game, controller, *player) {
            continue;
        }
        let player_count = record
            .counters
            .get(&kind)
            .copied()
            .unwrap_or(CheckedI64::ZERO);
        count = count
            .checked_add(player_count)
            .map_err(|_| CharacteristicError::NumericOverflow)?;
    }
    apply_scaled_delta(
        current,
        PowerToughnessDelta {
            power: CheckedI64::new(power),
            toughness: CheckedI64::new(toughness),
        },
        count,
    )?;
    Ok(true)
}
