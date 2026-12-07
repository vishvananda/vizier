use vizier_rules::{ActionKind, RandomHandProcedureKind, Register};

use super::{
    CoreActionEffect, EvaluationError, ProgramEffect, RegisterFile, int_value, player_value,
};

pub(super) fn evaluate_random_hand_procedure(
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let [player, mode] = inputs else {
        return Err(EvaluationError::UnsupportedAction(
            ActionKind::RandomHandProcedure,
        ));
    };
    let player = player_value(registers, player.index)?;
    let procedure = RandomHandProcedureKind::from_operand(int_value(registers, mode.index)?)
        .ok_or(EvaluationError::UnsupportedAction(
            ActionKind::RandomHandProcedure,
        ))?;
    match procedure {
        RandomHandProcedureKind::RevealAndDiscardRandomCreature => {
            effects.push(ProgramEffect::CoreAction(
                CoreActionEffect::RevealHandAndDiscardRandomCreature { player },
            ));
        }
        RandomHandProcedureKind::RevealRandomCardForConditionalLife => {
            effects.push(ProgramEffect::CoreAction(
                CoreActionEffect::RevealRandomHandCardForConditionalLife { player },
            ));
        }
        RandomHandProcedureKind::RevealRandomCardAndExchangeOwnership => {
            effects.push(ProgramEffect::CoreAction(
                CoreActionEffect::RandomHandOwnershipExchange { player },
            ));
        }
    }
    Ok(())
}
