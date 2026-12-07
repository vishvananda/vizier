use vizier_rules::{
    ActionKind, DurationKind, ObjectRelationKind, Operation, ProgramKind, QueryKind, SelectorKind,
    ValueType,
};

use super::{ProgramDecoder, RulesTextErrorKind};

impl ProgramDecoder<'_> {
    pub(in crate::rules_text) fn require_combat_reassignment(
        &self,
        exchange_attackers: bool,
    ) -> Result<(), RulesTextErrorKind> {
        let [targets, exchange] = self.action(vizier_rules::ActionKind::ReassignCombatBlocks)?
        else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "combat reassignment operands",
            ));
        };
        if targets.value_type != vizier_rules::ValueType::TargetSet
            || self.boolean(*exchange)? != exchange_attackers
        {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "combat reassignment mode",
            ));
        }
        Ok(())
    }

    pub(crate) fn blocked_count_pump_modification(&self) -> Result<(i64, i64), RulesTextErrorKind> {
        let [source, ability] = self.program.parameters.as_slice() else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "blocked-count source and ability parameters",
            ));
        };
        if self.program.kind != ProgramKind::Resolution
            || source.value_type != ValueType::Object
            || ability.value_type != ValueType::Ability
        {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "typed blocked-count resolution program",
            ));
        }
        let [
            Operation::ConstInt {
                out: relation,
                value: relation_value,
            },
            Operation::Select {
                out: blockers,
                selector: SelectorKind::RelatedObjectsOfObject,
                inputs: selection_inputs,
                maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Query {
                out: blocker_count,
                kind: QueryKind::ObjectSetSize,
                inputs: count_inputs,
            },
            Operation::ConstInt {
                out: first,
                value: 1,
            },
            Operation::CheckedSubtractFloorZero {
                out: beyond_first,
                left: counted,
                right: subtracted,
            },
            Operation::ConstInt {
                out: power_modification,
                value: power,
            },
            Operation::CheckedMultiply {
                out: power_delta,
                left: power_multiplicand,
                right: power_multiplier,
            },
            remainder @ ..,
        ] = self.program.operations.as_slice()
        else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "blocked-count operations",
            ));
        };
        let (toughness, toughness_delta, tail) = match remainder {
            [
                Operation::ConstInt {
                    out: modifier,
                    value,
                },
                Operation::CheckedMultiply { out, left, right },
                tail @ ..,
            ] if left == beyond_first && right == modifier => (*value, out, tail),
            _ => (*power, power_delta, remainder),
        };
        let [
            Operation::Capture {
                capture_tag: 0,
                value: captured_source,
            },
            Operation::Capture {
                capture_tag: 1,
                value: captured_power,
            },
            Operation::Capture {
                capture_tag: 2,
                value: captured_toughness,
            },
            Operation::ConstDuration {
                out: duration,
                value: DurationKind::UntilEndOfTurn,
            },
            Operation::ApplyAction {
                kind: ActionKind::CreateContinuousEffect,
                inputs: action_inputs,
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ] = tail
        else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "blocked-count continuous effect",
            ));
        };
        if *relation_value != ObjectRelationKind::CombatOpponent.runtime_tag()
            || selection_inputs.as_slice() != [*source, *relation]
            || count_inputs.as_slice() != [*blockers]
            || counted != blocker_count
            || subtracted != first
            || power_multiplicand != beyond_first
            || power_multiplier != power_modification
            || captured_source != source
            || captured_power != power_delta
            || captured_toughness != toughness_delta
            || action_inputs.as_slice() != [*ability, *duration]
        {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "blocked-count operands",
            ));
        }
        Ok((*power, toughness))
    }
}
