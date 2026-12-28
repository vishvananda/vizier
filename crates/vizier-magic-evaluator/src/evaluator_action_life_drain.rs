use super::super::{
    CoreActionEffect, EvaluationError, ProgramEffect, RegisterFile, int_value, player_set_value,
    player_value,
};
use vizier_rules::Register;

pub(super) fn evaluate(
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let [players, controller, amount] = inputs else {
        return Err(EvaluationError::UnsupportedAction(
            vizier_rules::ActionKind::DrainOpponentLife,
        ));
    };
    let amount = int_value(registers, amount.index)?;
    if amount < 0 {
        return Err(EvaluationError::InvalidActionCount(amount));
    }
    effects.push(ProgramEffect::CoreAction(
        CoreActionEffect::DrainOpponentLife {
            players: player_set_value(registers, players.index)?.to_vec(),
            controller: player_value(registers, controller.index)?,
            amount,
        },
    ));
    Ok(())
}

#[cfg(any(test, feature = "test-support"))]
pub mod tests {
    use super::{
        CoreActionEffect, EvaluationError, ProgramEffect, Register, RegisterFile, evaluate,
    };
    use crate::RuntimeValue;
    use vizier_core::PlayerId;
    use vizier_rules::ValueType;

    pub fn drain_preserves_selected_players_and_refuses_negative_amounts() {
        let inputs = [
            Register::new(0, ValueType::PlayerSet),
            Register::new(1, ValueType::Player),
            Register::new(2, ValueType::Int),
        ];
        let mut registers = RegisterFile::new(3);
        registers.insert(0, RuntimeValue::PlayerSet(vec![PlayerId(1), PlayerId(2)]));
        registers.insert(1, RuntimeValue::Player(PlayerId(1)));
        registers.insert(2, RuntimeValue::Int(1));
        let mut effects = Vec::new();
        evaluate(&inputs, &registers, &mut effects).unwrap();
        assert_eq!(
            effects,
            [ProgramEffect::CoreAction(
                CoreActionEffect::DrainOpponentLife {
                    players: vec![PlayerId(1), PlayerId(2)],
                    controller: PlayerId(1),
                    amount: 1,
                }
            )]
        );
        registers.insert(2, RuntimeValue::Int(-1));
        effects.clear();
        assert_eq!(
            evaluate(&inputs, &registers, &mut effects),
            Err(EvaluationError::InvalidActionCount(-1))
        );
        assert!(effects.is_empty());
    }
}
