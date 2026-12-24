use super::{EvaluationError, ProgramEffect, RegisterFile, player_value, target_value};
use vizier_rules::{ActionKind, Register};

pub(super) fn evaluate(
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let [source, battlefield, controller, defender, defending_player] = inputs else {
        return Err(EvaluationError::UnsupportedAction(
            ActionKind::PutTappedAttacking,
        ));
    };
    let controller = player_value(registers, controller.index)?;
    effects.push(ProgramEffect::RelocateObject {
        target: target_value(registers, source.index)?.clone(),
        destination: super::region_value(registers, battlefield.index)?,
        controller,
        followups: crate::game::evaluator::RelocationEffects {
            tapped: false,
            attacking: Some(crate::game::ninjutsu::AttackingEntry {
                controller,
                defender: target_value(registers, defender.index)?.clone(),
                defending_player: player_value(registers, defending_player.index)?,
            }),
            chooses_attacked: false,
            granted: None,
            exile_on_departure: false,
            counter_change: None,
            unearth: None,
            suspect: false,
        },
    });
    Ok(())
}
