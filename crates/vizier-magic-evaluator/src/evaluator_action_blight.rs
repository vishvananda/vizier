//! Checked operands for the shared blight rule.
use super::{
    ActionKind, CoreActionEffect, EvaluationError, ProgramEffect, Register, RegisterFile,
    int_value, player_value,
};

pub(super) fn evaluate(
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let [controller, amount] = inputs else {
        return Err(EvaluationError::UnsupportedAction(
            ActionKind::PerformBlight,
        ));
    };
    let amount = u16::try_from(int_value(registers, amount.index)?)
        .ok()
        .filter(|amount| *amount > 0)
        .ok_or(EvaluationError::UnsupportedAction(
            ActionKind::PerformBlight,
        ))?;
    effects.push(ProgramEffect::CoreAction(CoreActionEffect::PerformBlight {
        controller: player_value(registers, controller.index)?,
        amount,
    }));
    Ok(())
}

#[cfg(any(test, feature = "test-support"))]
pub mod tests {
    use super::{CoreActionEffect, ProgramEffect, Register, RegisterFile, evaluate};
    use crate::RuntimeValue;
    use vizier_core::PlayerId;
    use vizier_rules::ValueType;
    pub fn blight_preserves_payer_and_amount_and_refuses_invalid_operands() {
        let inputs = [
            Register::new(0, ValueType::Player),
            Register::new(1, ValueType::Int),
        ];
        let mut registers = RegisterFile::new(2);
        registers.insert(0, RuntimeValue::Player(PlayerId(2)));
        for amount in [1, 2, i64::from(u16::MAX)] {
            registers.insert(1, RuntimeValue::Int(amount));
            let mut effects = Vec::new();
            evaluate(&inputs, &registers, &mut effects).unwrap();
            assert_eq!(
                effects,
                vec![ProgramEffect::CoreAction(CoreActionEffect::PerformBlight {
                    controller: PlayerId(2),
                    amount: u16::try_from(amount).unwrap()
                })]
            );
        }
        for amount in [-1, 0, i64::from(u16::MAX) + 1] {
            registers.insert(1, RuntimeValue::Int(amount));
            let mut effects = Vec::new();
            assert!(evaluate(&inputs, &registers, &mut effects).is_err());
            assert!(effects.is_empty());
        }
        registers.insert(1, RuntimeValue::Int(1));
        registers.insert(0, RuntimeValue::Bool(true));
        assert!(evaluate(&inputs, &registers, &mut Vec::new()).is_err());
        assert!(evaluate(&inputs[..1], &registers, &mut Vec::new()).is_err());
    }
}
