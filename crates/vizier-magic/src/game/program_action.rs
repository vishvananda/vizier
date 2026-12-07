//! Structural inspection for typed actions nested in verified programs.

use vizier_rules::{
    ActionKind, DurationCondition, DurationKind, DurationObject, Operation, ProposalKind,
};

pub(super) fn turns_face_up(operations: &[Operation]) -> bool {
    contains(operations, ActionKind::TurnSourceFaceUp)
        || contains(operations, ActionKind::TurnSourceFaceUpWithPlusOneCounter)
}

pub(super) fn contains(operations: &[Operation], expected: ActionKind) -> bool {
    any(
        operations,
        &|operation| matches!(operation, Operation::ApplyAction { kind, .. } if *kind == expected),
    )
}

pub(super) fn proposes(operations: &[Operation], expected: ProposalKind) -> bool {
    any(
        operations,
        &|operation| matches!(operation, Operation::ProposeEvent { kind, .. } if *kind == expected),
    )
}

pub(super) fn source_tap_duration(duration: &DurationKind) -> bool {
    match duration {
        DurationKind::WhileSourceRemainsTapped => true,
        DurationKind::WhileConditions(conditions) => conditions.iter().any(|condition| {
            matches!(
                condition,
                DurationCondition::ObjectIsTapped {
                    object: DurationObject::Source
                }
            )
        }),
        _ => false,
    }
}

pub(super) fn records_source_tap(
    catalog: &vizier_content_magic::DefinitionCatalog,
    ability: vizier_content_magic::AbilityDefId,
    program: vizier_content_magic::ProgramId,
) -> bool {
    catalog
        .ability(ability)
        .and_then(|definition| definition.activation.as_ref())
        .is_some_and(|cost| cost.taps_source)
        && catalog.program(program).is_some_and(|program| {
            any(&program.operations, &|operation| {
                matches!(operation, Operation::ConstDuration { value, .. } if source_tap_duration(value))
            })
        })
}

pub(super) fn source_control_duration(duration: &DurationKind) -> bool {
    matches!(duration, DurationKind::WhileConditions(conditions)
        if conditions.iter().any(|condition| matches!(condition,
            DurationCondition::ObjectControlledBy { object: DurationObject::Source, .. })))
}

pub(super) fn records_source_control(
    catalog: &vizier_content_magic::DefinitionCatalog,
    program: vizier_content_magic::ProgramId,
) -> bool {
    catalog.program(program).is_some_and(|program| {
        any(&program.operations, &|operation| {
            matches!(operation, Operation::ConstDuration { value, .. } if source_control_duration(value))
        })
    })
}

fn any(operations: &[Operation], predicate: &impl Fn(&Operation) -> bool) -> bool {
    operations.iter().any(|operation| {
        predicate(operation)
            || match operation {
                Operation::If {
                    then_operations,
                    else_operations,
                    ..
                } => any(then_operations, predicate) || any(else_operations, predicate),
                Operation::ForEach { operations, .. }
                | Operation::Simultaneous { operations, .. }
                | Operation::ProposeZoneMoveThen { operations, .. } => any(operations, predicate),
                _ => false,
            }
    })
}

pub(super) fn item_bound(operations: &[Operation], expected: ActionKind) -> Option<u16> {
    operations.iter().find_map(|operation| match operation {
        Operation::ApplyAction {
            kind, item_bound, ..
        } if *kind == expected => Some(*item_bound),
        Operation::If {
            then_operations,
            else_operations,
            ..
        } => {
            item_bound(then_operations, expected).or_else(|| item_bound(else_operations, expected))
        }
        Operation::ForEach { operations, .. }
        | Operation::Simultaneous { operations, .. }
        | Operation::ProposeZoneMoveThen { operations, .. } => item_bound(operations, expected),
        _ => None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use vizier_rules::{Register, ValueType};

    #[test]
    fn finds_actions_nested_in_bounded_control_flow() {
        let condition = Register::new(0, ValueType::Bool);
        let objects = Register::new(1, ValueType::ObjectSet);
        let object = Register::new(2, ValueType::Object);
        let operations = vec![Operation::If {
            condition,
            then_operations: vec![Operation::ForEach {
                collection: objects,
                item: object,
                maximum: 4,
                authority: vizier_rules::IterationAuthority::FiniteCollection,
                operations: vec![Operation::ApplyAction {
                    kind: ActionKind::SacrificeObject,
                    inputs: Vec::new(),
                    continuation_slot: None,
                    item_bound: 1,
                }],
            }],
            else_operations: Vec::new(),
        }];

        assert!(contains(&operations, ActionKind::SacrificeObject));
        assert!(!contains(&operations, ActionKind::MayAttachObject));
        assert_eq!(
            item_bound(&operations, ActionKind::SacrificeObject),
            Some(1)
        );
        assert_eq!(item_bound(&operations, ActionKind::MayAttachObject), None);
    }
}
