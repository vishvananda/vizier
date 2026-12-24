//! Structural inspection for typed actions nested in verified programs.

use vizier_rules::{
    ActionKind, DurationCondition, DurationKind, DurationObject, Operation, ProposalKind, Register,
};

pub(super) use vizier_content_magic::any_operation as any;

/// The special action of rule 116.2b: the program turns its own source face
/// up. "Turn target creature face up" uses the same action on a target, but it
/// is an ordinary ability that uses the stack (rule 602.2a).
pub(super) fn turns_source_face_up(operations: &[Operation]) -> bool {
    let turned = |object: &Register| {
        any(operations, &|operation| {
            matches!(operation, Operation::ApplyAction {
                kind: ActionKind::TurnSourceFaceUp
                    | ActionKind::TurnSourceFaceUpWithPlusOneCounter,
                inputs,
                ..
            } if inputs.first() == Some(object))
        })
    };
    any(operations, &|operation| {
        matches!(operation, Operation::ValidateTarget {
            target,
            target_spec: vizier_rules::LIVE_SOURCE_OBJECT_TARGET_SPEC,
        } if turned(target))
    })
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
    use vizier_rules::ValueType;

    #[test]
    fn only_a_source_that_turns_itself_face_up_is_a_special_action() {
        let object = Register::new(0, ValueType::Target);
        let program = |target_spec| {
            [
                Operation::ValidateTarget {
                    target: object,
                    target_spec,
                },
                Operation::ApplyAction {
                    kind: ActionKind::TurnSourceFaceUp,
                    inputs: vec![object],
                    continuation_slot: None,
                    item_bound: 1,
                },
            ]
        };

        assert!(turns_source_face_up(&program(
            vizier_rules::LIVE_SOURCE_OBJECT_TARGET_SPEC
        )));
        assert!(!turns_source_face_up(&program(1)));
    }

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
