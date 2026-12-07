use vizier_rules::{
    ActionKind, Operation, ProgramKind, Register, ScheduleBoundaryKind, ScheduleStep, ValueType,
};

use crate::counter_payment::CounterPaymentAmount;
use crate::{CounterPaymentSpec, NumberExpr, NumberVariable};

use super::super::token::RulesTextErrorKind;
use super::ProgramDecoder;

impl ProgramDecoder<'_> {
    pub(in crate::rules_text) fn has_upkeep_schedule_tail(&self) -> bool {
        scheduled_prefix(self.program).is_some()
    }

    pub(in crate::rules_text) fn counter_payment(
        &self,
    ) -> Result<(CounterPaymentAmount, bool, bool), RulesTextErrorKind> {
        let invalid =
            || RulesTextErrorKind::InvalidProgramShape("typed target-controller counter payment");
        let [target, amount, tap, empty] =
            self.unique_action(ActionKind::CounterTargetUnlessControllerPays)?
        else {
            return Err(invalid());
        };
        let registers = [target, amount, tap, empty];
        let (operations, parameters, scheduled) =
            if let Some((operations, ability)) = scheduled_prefix(self.program) {
                let parameters = self
                    .program
                    .parameters
                    .strip_suffix(std::slice::from_ref(&ability))
                    .ok_or_else(invalid)?;
                (operations, parameters, true)
            } else {
                (
                    self.program.operations.as_slice(),
                    self.program.parameters.as_slice(),
                    false,
                )
            };
        if self.program.kind != ProgramKind::Resolution
            || !self.program.captures.is_empty()
            || target.value_type != ValueType::Target
            || amount.value_type != ValueType::Int
            || tap.value_type != ValueType::Bool
            || empty.value_type != ValueType::Bool
            || registers.iter().enumerate().any(|(index, register)| {
                registers[..index]
                    .iter()
                    .any(|other| other.index == register.index)
            })
        {
            return Err(invalid());
        }
        let [
            Operation::ValidateTarget {
                target: validated,
                target_spec: 1,
            },
            rest @ ..,
        ] = operations
        else {
            return Err(invalid());
        };
        if validated != target {
            return Err(invalid());
        }
        let (expression, rest) = match rest {
            [Operation::ConstInt { out, value }, rest @ ..]
                if out == amount && *value >= 0 && parameters == [*target] =>
            {
                (
                    CounterPaymentAmount::Mana(NumberExpr::Constant(*value)),
                    rest,
                )
            }
            [Operation::ConstInt { out, value }, rest @ ..]
                if out == amount
                    && *value == CounterPaymentSpec::TARGET_TOUGHNESS_SENTINEL
                    && parameters == [*target] =>
            {
                (CounterPaymentAmount::TargetToughness, rest)
            }
            [Operation::ConstInt { out, value }, rest @ ..]
                if out == amount && parameters == [*target] =>
            {
                let Some((colored, generic)) = CounterPaymentSpec::decode_mana_alternatives(*value)
                else {
                    return Err(invalid());
                };
                (
                    CounterPaymentAmount::ManaAlternatives { colored, generic },
                    rest,
                )
            }
            rest if parameters == [*target, *amount] => (
                CounterPaymentAmount::Mana(NumberExpr::Variable(NumberVariable::ChosenX)),
                rest,
            ),
            _ => return Err(invalid()),
        };
        let [
            Operation::ConstBool {
                out: tap_out,
                value: tap_value,
            },
            Operation::ConstBool {
                out: empty_out,
                value: empty_value,
            },
            Operation::ApplyAction {
                kind: ActionKind::CounterTargetUnlessControllerPays,
                inputs,
                continuation_slot: Some(0),
                item_bound: 1,
            },
            tail @ ..,
        ] = rest
        else {
            return Err(invalid());
        };
        if tap_out != tap || empty_out != empty || inputs != &[*target, *amount, *tap, *empty] {
            return Err(invalid());
        }
        if (scheduled && !tail.is_empty()) || (!scheduled && !matches!(tail, [Operation::Return])) {
            return Err(invalid());
        }
        Ok((expression, *tap_value, *empty_value))
    }
}

fn scheduled_prefix(program: &vizier_rules::Program) -> Option<(&[Operation], Register)> {
    let tail_start = program.operations.len().checked_sub(3)?;
    let (operations, tail) = program.operations.split_at_checked(tail_start)?;
    let [
        Operation::ConstScheduleBoundary {
            out: boundary,
            value,
        },
        Operation::ApplyAction {
            kind: ActionKind::ScheduleProgram,
            inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ] = tail
    else {
        return None;
    };
    let [ability, scheduled_boundary] = inputs.as_slice() else {
        return None;
    };
    if boundary.value_type != ValueType::ScheduleBoundary
        || ability.value_type != ValueType::Ability
        || !program.parameters.contains(ability)
        || *value != ScheduleBoundaryKind::any(ScheduleStep::Upkeep)
        || inputs.as_slice() != [*ability, *scheduled_boundary]
        || *scheduled_boundary != *boundary
    {
        return None;
    }
    Some((operations, *ability))
}
