//! A delayed instruction follows the exact created incarnations as one batch.
use std::collections::BTreeSet;
use vizier_rules::{Capability, Operation, Program, ProgramKind, Register, ValueType};

#[must_use]
pub fn captured_set_exile_program() -> Program {
    let objects = Register::new(0, ValueType::ObjectSet);
    let controller = Register::new(1, ValueType::Player);
    let exile = Register::new(2, ValueType::Region);
    let object = Register::new(3, ValueType::Object);
    let current = Register::new(4, ValueType::Object);
    let target = Register::new(5, ValueType::Target);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![objects, controller],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::StateQuery,
            Capability::RegionQuery,
            Capability::ZoneMoveProposal,
        ]),
        operations: vec![
            Operation::ResolveRegion {
                out: exile,
                kind: vizier_rules::RegionKind::Exile,
                owner: None,
            },
            Operation::Simultaneous {
                maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
                operations: vec![Operation::ForEach {
                    collection: objects,
                    item: object,
                    maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
                    authority: vizier_rules::IterationAuthority::FiniteCollection,
                    operations: vec![
                        Operation::Query {
                            out: current,
                            kind: vizier_rules::QueryKind::CurrentObject,
                            inputs: vec![object],
                        },
                        Operation::AsTarget {
                            out: target,
                            input: current,
                        },
                        Operation::ProposeEvent {
                            kind: vizier_rules::ProposalKind::ZoneMove,
                            inputs: vec![target, exile, controller],
                        },
                    ],
                }],
            },
            Operation::Return,
        ],
    }
}

/// Destroy the captured objects that are still on the battlefield, together
/// (701.8a). The captured player is not read; the signature matches the other
/// captured-set payloads.
#[must_use]
pub fn captured_set_destroy_program(regeneration: bool) -> Program {
    let objects = Register::new(0, ValueType::ObjectSet);
    let controller = Register::new(1, ValueType::Player);
    let allowed = Register::new(2, ValueType::Bool);
    let kind = vizier_rules::ActionKind::DestroyObjects;
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![objects, controller],
        captures: Vec::new(),
        required_capabilities: kind
            .contract()
            .required_capabilities
            .iter()
            .copied()
            .chain([Capability::CoreAction(kind)])
            .collect(),
        operations: vec![
            Operation::ConstBool {
                out: allowed,
                value: regeneration,
            },
            Operation::ApplyAction {
                kind,
                inputs: vec![objects, allowed],
                continuation_slot: None,
                item_bound: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Return,
        ],
    }
}

/// Whether a program is one of the two forms of the captured-set destruction.
#[must_use]
pub fn is_captured_set_destroy(program: &Program) -> bool {
    [false, true]
        .into_iter()
        .any(|regeneration| *program == captured_set_destroy_program(regeneration))
}

/// Return exactly the captured exile incarnations still in exile, together.
/// The captured player is the delayed effect's controller, not the current
/// controller of the original source. Departed references are not followed.
#[must_use]
pub fn captured_exile_set_return_to_battlefield_program() -> Program {
    let objects = Register::new(0, ValueType::ObjectSet);
    let controller = Register::new(1, ValueType::Player);
    let exile = Register::new(2, ValueType::Region);
    let battlefield = Register::new(3, ValueType::Region);
    let present = Register::new(4, ValueType::ObjectSet);
    let object = Register::new(5, ValueType::Object);
    let target = Register::new(6, ValueType::Target);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![objects, controller],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::RegionQuery,
            Capability::CandidateSelection,
            Capability::ZoneMoveProposal,
        ]),
        operations: vec![
            Operation::ResolveRegion {
                out: exile,
                kind: vizier_rules::RegionKind::Exile,
                owner: None,
            },
            Operation::ResolveRegion {
                out: battlefield,
                kind: vizier_rules::RegionKind::Battlefield,
                owner: None,
            },
            Operation::Select {
                out: present,
                selector: vizier_rules::SelectorKind::ObjectsInSetInRegion,
                inputs: vec![objects, exile],
                maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Simultaneous {
                maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
                operations: vec![Operation::ForEach {
                    collection: present,
                    item: object,
                    maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
                    authority: vizier_rules::IterationAuthority::FiniteCollection,
                    operations: vec![
                        Operation::AsTarget {
                            out: target,
                            input: object,
                        },
                        Operation::ProposeEvent {
                            kind: vizier_rules::ProposalKind::ZoneMove,
                            inputs: vec![target, battlefield, controller],
                        },
                    ],
                }],
            },
            Operation::Return,
        ],
    }
}

#[cfg(test)]
mod return_tests {
    #[test]
    fn return_filters_exact_exile_references_before_simultaneous_moves() {
        use vizier_rules::{Operation, RegionKind, SelectorKind};
        let program = super::captured_exile_set_return_to_battlefield_program();
        vizier_rules::verify(&program, &vizier_rules::NativeRegistry::default()).unwrap();
        assert!(matches!(program.operations.as_slice(), [
            Operation::ResolveRegion { kind: RegionKind::Exile, .. },
            Operation::ResolveRegion { kind: RegionKind::Battlefield, .. },
            Operation::Select { selector: SelectorKind::ObjectsInSetInRegion, .. },
            Operation::Simultaneous { operations, .. },
            Operation::Return,
        ] if matches!(operations.as_slice(), [Operation::ForEach { operations, .. }]
            if matches!(operations.as_slice(), [Operation::AsTarget { .. }, Operation::ProposeEvent { .. }]))));
    }
}

/// Non-targeted optional selection of other controlled-and-owned nonland
/// permanents, followed by a staged exile and delayed return of its arrivals.
#[must_use]
pub fn selected_owned_nonland_exile_return_program() -> Program {
    use vizier_rules::{
        ActionKind, CaptureKind, CaptureSpec, ObjectSetZoneChangeMode, SelectorKind,
    };
    let source = Register::new(0, ValueType::Object);
    let controller = Register::new(1, ValueType::Player);
    let ability = Register::new(2, ValueType::Ability);
    let battlefield = Register::new(3, ValueType::Region);
    let all = Register::new(4, ValueType::ObjectSet);
    let controlled_objects = Register::new(5, ValueType::ObjectSet);
    let owned = Register::new(6, ValueType::ObjectSet);
    let other = Register::new(7, ValueType::ObjectSet);
    let land_mask = Register::new(8, ValueType::Int);
    let nonland = Register::new(9, ValueType::ObjectSet);
    let count = Register::new(10, ValueType::Int);
    let required = Register::new(11, ValueType::Bool);
    let chosen = Register::new(12, ValueType::ObjectSet);
    let mode = Register::new(13, ValueType::Int);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![source, controller, ability],
        captures: vec![CaptureSpec {
            tag: vizier_rules::SELECTED_OBJECTS_CAPTURE,
            kind: CaptureKind::ChosenValue,
            value_type: ValueType::ObjectSet,
        }],
        required_capabilities: BTreeSet::from([
            Capability::RegionQuery,
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::DiscardProposal,
            Capability::DrawProposal,
            Capability::RevealProposal,
            Capability::ZoneMoveProposal,
            Capability::CoreAction(ActionKind::ObjectSelection),
            Capability::CoreAction(ActionKind::ObjectSetZoneChange),
        ]),
        operations: vec![
            Operation::ResolveRegion {
                out: battlefield,
                kind: vizier_rules::RegionKind::Battlefield,
                owner: None,
            },
            Operation::Select {
                out: all,
                selector: SelectorKind::ObjectsInRegion,
                inputs: vec![battlefield],
                maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Select {
                out: controlled_objects,
                selector: SelectorKind::ObjectsInSetControlledByPlayer,
                inputs: vec![all, controller],
                maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Select {
                out: owned,
                selector: SelectorKind::ObjectsInSetOwnedByPlayer,
                inputs: vec![controlled_objects, controller],
                maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Select {
                out: other,
                selector: SelectorKind::ObjectsInSetOtherThanObject,
                inputs: vec![owned, source],
                maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::ConstInt {
                out: land_mask,
                value: i64::from(crate::PermanentType::Land.runtime_bit()),
            },
            Operation::Select {
                out: nonland,
                selector: SelectorKind::ObjectsInSetWithoutCardType,
                inputs: vec![other, land_mask],
                maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::ConstInt {
                out: count,
                value: i64::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS),
            },
            Operation::ConstBool {
                out: required,
                value: false,
            },
            Operation::ApplyAction {
                kind: ActionKind::ObjectSelection,
                inputs: vec![controller, nonland, count, required],
                continuation_slot: Some(0),
                item_bound: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::LoadCapture {
                out: chosen,
                capture_tag: vizier_rules::SELECTED_OBJECTS_CAPTURE,
            },
            Operation::ConstInt {
                out: mode,
                value: i64::from(ObjectSetZoneChangeMode::ExileAndReturnAtNextEndStep.tag()),
            },
            Operation::ApplyAction {
                kind: ActionKind::ObjectSetZoneChange,
                inputs: vec![chosen, mode, ability],
                continuation_slot: None,
                item_bound: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Return,
        ],
    }
}

#[cfg(test)]
mod selected_exile_tests {
    #[test]
    fn optional_selection_preserves_owned_controlled_nonland_and_delayed_mode() {
        use vizier_rules::{ActionKind, ObjectSetZoneChangeMode, Operation, SelectorKind};
        let program = super::selected_owned_nonland_exile_return_program();
        vizier_rules::verify(&program, &vizier_rules::NativeRegistry::default()).unwrap();
        let selectors: Vec<_> = program
            .operations
            .iter()
            .filter_map(|op| match op {
                Operation::Select { selector, .. } => Some(*selector),
                _ => None,
            })
            .collect();
        assert_eq!(
            selectors,
            [
                SelectorKind::ObjectsInRegion,
                SelectorKind::ObjectsInSetControlledByPlayer,
                SelectorKind::ObjectsInSetOwnedByPlayer,
                SelectorKind::ObjectsInSetOtherThanObject,
                SelectorKind::ObjectsInSetWithoutCardType
            ]
        );
        assert!(matches!(program.operations.as_slice(), [..,
            Operation::ConstBool { value: false, .. },
            Operation::ApplyAction { kind: ActionKind::ObjectSelection, inputs, continuation_slot: Some(0), .. },
            Operation::LoadCapture { capture_tag: vizier_rules::SELECTED_OBJECTS_CAPTURE, .. },
            Operation::ConstInt { value, .. },
            Operation::ApplyAction { kind: ActionKind::ObjectSetZoneChange, .. },
            Operation::Return,
        ] if inputs.len() == 4 && *value == i64::from(ObjectSetZoneChangeMode::ExileAndReturnAtNextEndStep.tag())));
    }
}
