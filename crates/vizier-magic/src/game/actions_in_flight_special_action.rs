//! Validation of effect-granted actions and replacement-owned choices.
use crate::game::in_flight::InFlightAction;
use crate::game::{EngineFault, MagicEngine};
use crate::state::EffectId;

pub(super) fn validate(
    engine: &MagicEngine,
    in_flight: &InFlightAction,
    effect: EffectId,
) -> Result<(), EngineFault> {
    let effect_payment = crate::game::effect_action::payment_permission(engine, effect)
        .is_some_and(|permission| permission.controller == in_flight.decision_player);
    let random_block_assignment = matches!(
        in_flight.stage,
        crate::game::in_flight::InFlightStage::ObjectChoice { .. }
    ) && crate::game::random_block_assignment::decision_player(
        engine, effect,
    ) == Some(in_flight.decision_player);
    let library_selection =
        matches!(
            in_flight.stage,
            crate::game::in_flight::InFlightStage::ObjectGroupChoice {
                kind: crate::game::ObjectGroupChoiceKind::LibrarySelection,
                ..
            }
        ) && crate::game::draw_selection_replacement::current_choice(engine, effect)
            .is_some_and(|(player, _)| player == in_flight.decision_player);
    let outside_game_selection =
        matches!(
            in_flight.stage,
            crate::game::in_flight::InFlightStage::ComponentChoice { .. }
        ) && crate::game::outside_game_replacement::current_choice(engine, effect)
            .is_some_and(|(player, _, _)| player == in_flight.decision_player);
    if !effect_payment && !random_block_assignment && !library_selection && !outside_game_selection
    {
        return Err(EngineFault::InvalidInFlightCast);
    }

    Ok(())
}
