use std::collections::BTreeSet;
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
    Register, SelectorKind, ValueType,
};

use crate::GrantedKeyword;

#[must_use]
pub fn resolution(
    keyword: GrantedKeyword,
    relation: vizier_rules::ObjectRelationKind,
    duration: &vizier_rules::DurationKind,
    kind: ProgramKind,
) -> Program {
    let source = Register::new(0, ValueType::Object);
    let ability = Register::new(1, ValueType::Ability);
    let attachment_relation = Register::new(2, ValueType::Int);
    let attached_objects = Register::new(3, ValueType::ObjectSet);
    let attached_object = Register::new(4, ValueType::Object);
    let shared_type_relation = Register::new(8, ValueType::Int);
    let shared_type_objects = Register::new(9, ValueType::ObjectSet);
    let object = Register::new(10, ValueType::Object);
    let other_objects = Register::new(11, ValueType::ObjectSet);

    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind,
        parameters: vec![source, ability],
        captures: vec![
            vizier_rules::CaptureSpec {
                tag: 0,
                kind: vizier_rules::CaptureKind::LockedTarget,
                value_type: ValueType::Target,
            },
            vizier_rules::CaptureSpec {
                tag: 1,
                kind: vizier_rules::CaptureKind::ChosenValue,
                value_type: ValueType::Int,
            },
        ],
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::CoreAction(ActionKind::CreateContinuousEffect),
        ]),
        operations: vec![
            Operation::ConstInt {
                out: attachment_relation,
                value: vizier_rules::ObjectRelationKind::Attachment.runtime_tag(),
            },
            Operation::Select {
                out: attached_objects,
                selector: SelectorKind::RelatedObjectsOfObject,
                inputs: vec![source, attachment_relation],
                maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::ForEach {
                collection: attached_objects,
                item: attached_object,
                maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
                authority: vizier_rules::IterationAuthority::FiniteCollection,
                operations: {
                    let mut operations =
                        grant_operations(attached_object, ability, keyword, duration.clone(), 5);
                    operations.extend([
                        Operation::ConstInt {
                            out: shared_type_relation,
                            value: relation.runtime_tag(),
                        },
                        Operation::Select {
                            out: shared_type_objects,
                            selector: SelectorKind::RelatedObjectsOfObject,
                            inputs: vec![attached_object, shared_type_relation],
                            maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
                        },
                        Operation::Select {
                            out: other_objects,
                            selector: SelectorKind::ObjectsInSetOtherThanObject,
                            inputs: vec![shared_type_objects, attached_object],
                            maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
                        },
                        Operation::ForEach {
                            collection: other_objects,
                            item: object,
                            maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
                            authority: vizier_rules::IterationAuthority::FiniteCollection,
                            operations: grant_operations(
                                object,
                                ability,
                                keyword,
                                duration.clone(),
                                12,
                            ),
                        },
                    ]);
                    operations
                },
            },
            Operation::Return,
        ],
    }
}

fn grant_operations(
    object: Register,
    ability: Register,
    keyword: GrantedKeyword,
    duration: vizier_rules::DurationKind,
    register_start: u16,
) -> Vec<Operation> {
    let target = Register::new(register_start, ValueType::Target);
    let keyword_register = Register::new(register_start + 1, ValueType::Int);
    let duration_register = Register::new(register_start + 2, ValueType::Duration);
    vec![
        Operation::AsTarget {
            out: target,
            input: object,
        },
        Operation::ConstInt {
            out: keyword_register,
            value: keyword.runtime_tag(),
        },
        Operation::Capture {
            capture_tag: 0,
            value: target,
        },
        Operation::Capture {
            capture_tag: 1,
            value: keyword_register,
        },
        Operation::ConstDuration {
            out: duration_register,
            value: duration,
        },
        Operation::ApplyAction {
            kind: ActionKind::CreateContinuousEffect,
            inputs: vec![ability, duration_register],
            continuation_slot: None,
            item_bound: 1,
        },
    ]
}
