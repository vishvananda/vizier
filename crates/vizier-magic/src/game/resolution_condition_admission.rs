//! Refuse a condition program that asks about a resolving spell or ability.
//!
//! A trigger condition, a cost condition, an activation condition and the
//! guard or count of a static ability all run with no resolution. A query
//! that only a resolution answers would stop the game when the condition is
//! first read, so the card is refused when the pack loads.

use vizier_content_magic::{AbilityDefinition, PermanentSetQuantifier, ProgramId};
use vizier_rules::{Operation, Program, ProgramKind, QueryKind};

/// Every program that the game runs as a condition or a count of `definition`.
pub(super) fn programs(definition: &AbilityDefinition) -> impl Iterator<Item = ProgramId> + '_ {
    let statics = definition.static_contributions.iter().flat_map(|item| {
        let guard = item.condition.as_ref().and_then(|condition| {
            if let PermanentSetQuantifier::Program(program) = condition.quantifier {
                Some(program)
            } else {
                None
            }
        });
        guard
            .into_iter()
            .chain(item.value.map(|value| value.program))
    });
    let trigger = definition
        .trigger
        .as_ref()
        .and_then(|trigger| trigger.condition_program);
    let adjustment = definition
        .activation
        .as_ref()
        .and_then(|activation| activation.cost_adjustment)
        .map(|adjustment| adjustment.program);
    let beside = definition
        .trigger
        .as_ref()
        .and_then(|trigger| crate::game::trigger_event_values::beside_program(trigger));
    statics
        .chain(trigger)
        .chain(beside)
        .chain(adjustment)
        .chain(definition.programs.condition)
}

/// Whether the game can answer each query of `program` with no resolution.
/// The work is linear in the program.
///
/// `entry` is the condition of a replacement: the entry that asks it also
/// answers for the payment of the spell that enters (rule 614.12).
pub(super) fn answered(program: &Program, entry: bool) -> bool {
    program.kind != ProgramKind::TriggerCondition || operations_answered(&program.operations, entry)
}

fn operations_answered(operations: &[Operation], entry: bool) -> bool {
    operations.iter().all(|operation| {
        if let Operation::Query { kind, .. } = operation {
            !crate::game::evaluator::reads_resolution(*kind)
                || entry
                    && matches!(
                        kind,
                        QueryKind::SpellManaSpent | QueryKind::SpellManaColorsSpent
                    )
        } else if let Operation::If {
            then_operations,
            else_operations,
            ..
        } = operation
        {
            operations_answered(then_operations, entry)
                && operations_answered(else_operations, entry)
        } else if let Operation::ForEach { operations, .. } = operation {
            operations_answered(operations, entry)
        } else {
            true
        }
    })
}

#[cfg(test)]
mod tests {
    use super::answered;
    use vizier_rules::{Operation, Program, ProgramKind, QueryKind, Register, ValueType};

    fn condition(kind: QueryKind, nested: bool) -> Program {
        let register = |index| Register {
            index,
            value_type: ValueType::Bool,
        };
        let query = Operation::Query {
            out: register(0),
            kind,
            inputs: Vec::new(),
        };
        let operations = if nested {
            vec![Operation::If {
                condition: register(1),
                then_operations: Vec::new(),
                else_operations: vec![query],
            }]
        } else {
            vec![query]
        };
        Program {
            version: vizier_rules::IR_VERSION,
            continuation_version: vizier_rules::CONTINUATION_VERSION,
            kind: ProgramKind::TriggerCondition,
            parameters: Vec::new(),
            captures: Vec::new(),
            required_capabilities: std::collections::BTreeSet::new(),
            operations,
        }
    }

    #[test]
    fn a_condition_that_only_a_resolution_answers_is_refused() {
        for nested in [false, true] {
            assert!(!answered(
                &condition(QueryKind::SpellWasKicked, nested),
                false
            ));
            assert!(!answered(
                &condition(QueryKind::SpellManaSpent, nested),
                false
            ));
            assert!(answered(
                &condition(QueryKind::PlayerCardsDrawnThisTurn, nested),
                false
            ));
            assert!(answered(
                &condition(QueryKind::SpellManaSpent, nested),
                true
            ));
        }
    }
}
