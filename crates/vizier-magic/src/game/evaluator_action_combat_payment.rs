use super::{
    ActionKind, EvaluationError, ProgramEffect, Register, RegisterFile, ability_value, bool_value,
    int_value, target_set_value,
};
use crate::state::{Color, ManaKind};

pub(super) fn evaluate(
    inputs: &[Register],
    registers: &RegisterFile,
    item_bound: u16,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let [
        ability,
        targets,
        full_payment,
        partial_payment,
        grant_first_strike,
        optional_color @ ..,
    ] = inputs
    else {
        return Err(EvaluationError::UnsupportedAction(
            ActionKind::CombatTargetPaymentChoice,
        ));
    };
    let targets = target_set_value(registers, targets.index)?;
    if targets.len() > usize::from(item_bound) {
        return Err(EvaluationError::SelectionBoundExceeded {
            actual: targets.len(),
            maximum: item_bound,
        });
    }
    let full_payment = int_value(registers, full_payment.index)?;
    let partial_payment = int_value(registers, partial_payment.index)?;
    let first_strike = bool_value(registers, grant_first_strike.index)?;
    let color = match optional_color {
        [] => None,
        [color] if !first_strike && full_payment == partial_payment => {
            u32::try_from(full_payment)
                .map_err(|_| EvaluationError::InvalidManaAmount(full_payment))?;
            Some(payment_color(int_value(registers, color.index)?)?)
        }
        _ => {
            return Err(EvaluationError::UnsupportedAction(
                ActionKind::CombatTargetPaymentChoice,
            ));
        }
    };
    effects.push(ProgramEffect::CombatTargetPayment {
        ability: ability_value(registers, ability.index)?,
        targets: targets.to_vec(),
        full_payment,
        partial_payment,
        unpaid_blockers_gain_first_strike: first_strike,
        color,
    });
    Ok(())
}

fn payment_color(tag: i64) -> Result<Color, EvaluationError> {
    match super::mana_kind(tag)? {
        ManaKind::White => Ok(Color::White),
        ManaKind::Blue => Ok(Color::Blue),
        ManaKind::Black => Ok(Color::Black),
        ManaKind::Red => Ok(Color::Red),
        ManaKind::Green => Ok(Color::Green),
        ManaKind::Colorless => Err(EvaluationError::InvalidManaKind(tag)),
    }
}

#[cfg(test)]
mod tests {
    use super::{ActionKind, EvaluationError, Register, RegisterFile, evaluate};
    use crate::game::evaluator::RuntimeValue;
    use vizier_content_magic::AbilityDefId;
    use vizier_rules::ValueType;

    #[test]
    fn colored_combat_payment_refuses_partial_payment_and_first_strike() {
        let inputs = [
            Register::new(0, ValueType::Ability),
            Register::new(1, ValueType::TargetSet),
            Register::new(2, ValueType::Int),
            Register::new(3, ValueType::Int),
            Register::new(4, ValueType::Bool),
            Register::new(5, ValueType::Int),
        ];
        let mut registers = RegisterFile::new(inputs.len());
        registers.insert(0, RuntimeValue::Ability(AbilityDefId::from_index(2)));
        registers.insert(1, RuntimeValue::TargetSet(Vec::new()));
        registers.insert(2, RuntimeValue::Int(2));
        registers.insert(5, RuntimeValue::Int(3));
        for (partial, first_strike) in [(1, false), (2, true)] {
            registers.insert(3, RuntimeValue::Int(partial));
            registers.insert(4, RuntimeValue::Bool(first_strike));
            let mut effects = Vec::new();
            assert_eq!(
                evaluate(&inputs, &registers, 1, &mut effects),
                Err(EvaluationError::UnsupportedAction(
                    ActionKind::CombatTargetPaymentChoice,
                ))
            );
            assert!(effects.is_empty());
        }
    }
}
