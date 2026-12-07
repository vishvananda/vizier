use vizier_rules::{ActionKind, Operation, ScheduleBoundaryKind, ValueType};

use super::super::token::RulesTextErrorKind;
use super::ProgramDecoder;

impl ProgramDecoder<'_> {
    pub(in crate::rules_text) fn scheduled_cancellation(
        &self,
    ) -> Result<(ScheduleBoundaryKind, u32), RulesTextErrorKind> {
        let [ability, player] = self.program.parameters.as_slice() else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "cancellable schedule parameters",
            ));
        };
        let [
            Operation::ConstScheduleBoundary {
                out: boundary,
                value,
            },
            Operation::ConstInt {
                out: cost,
                value: amount,
            },
            Operation::ApplyAction {
                kind: ActionKind::ScheduleCancellableProgram,
                inputs,
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ] = self.program.operations.as_slice()
        else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "typed cancellable scheduled effect program",
            ));
        };
        if self.program.kind != vizier_rules::ProgramKind::TriggerResolution
            || !self.program.captures.is_empty()
            || boundary.value_type != ValueType::ScheduleBoundary
            || cost.value_type != ValueType::Int
            || ability.value_type != ValueType::Ability
            || player.value_type != ValueType::Player
            || inputs.as_slice() != [*ability, *boundary, *player, *cost]
        {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "typed cancellable scheduled effect operands",
            ));
        }
        let cost = u32::try_from(*amount)
            .ok()
            .filter(|cost| (1..=u32::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)).contains(cost))
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "positive cancellable schedule cost",
            ))?;
        Ok((*value, cost))
    }
}
