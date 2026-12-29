//! A delayed instruction follows the exact created incarnations as one batch.
use std::collections::BTreeSet;
use vizier_rules::{Capability, Operation, Program, ProgramKind, Register, ValueType};

#[must_use]
pub fn captured_set_exile_program() -> Program {
    let (mut program, _) = exile_body();
    program.operations.push(Operation::Return);
    program
}

// The callers choose whether to guard the batch before ending the program.
fn exile_body() -> (Program, Register) {
    let objects = Register::new(0, ValueType::ObjectSet);
    let controller = Register::new(1, ValueType::Player);
    let exile = Register::new(2, ValueType::Region);
    let object = Register::new(3, ValueType::Object);
    let present = Register::new(4, ValueType::ObjectSet);
    let target = Register::new(5, ValueType::Target);
    let program = Program {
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
            // Keep the exact captured incarnations. CurrentObject follows a
            // retained reference to its successor after a zone change.
            Operation::Select {
                out: present,
                selector: vizier_rules::SelectorKind::PresentObjects,
                inputs: vec![objects],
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
                            inputs: vec![target, exile, controller],
                        },
                    ],
                }],
            },
        ],
    };
    (program, controller)
}

#[cfg(test)]
mod created_incarnation_tests {
    #[test]
    fn exile_uses_only_present_members_of_the_captured_set() {
        use vizier_rules::{Operation, RegionKind, SelectorKind, ValueType};

        let program = super::captured_set_exile_program();
        vizier_rules::verify(&program, &vizier_rules::NativeRegistry::default()).unwrap();
        let [objects, controller] = program.parameters.as_slice() else {
            panic!("expected captured set and controller");
        };
        assert_eq!(objects.value_type, ValueType::ObjectSet);
        assert!(matches!(program.operations.as_slice(), [
            Operation::ResolveRegion { out: exile, kind: RegionKind::Exile, owner: None },
            Operation::Select { out: present, selector: SelectorKind::PresentObjects, inputs, maximum },
            Operation::Simultaneous { maximum: batch_max, operations },
            Operation::Return,
        ] if inputs == &vec![*objects]
            && *maximum == vizier_rules::MAXIMUM_BOUNDED_ITEMS
            && *batch_max == vizier_rules::MAXIMUM_BOUNDED_ITEMS
            && matches!(operations.as_slice(), [Operation::ForEach {
                collection, item, maximum: each_max, operations, ..
            }] if collection == present
                && *each_max == vizier_rules::MAXIMUM_BOUNDED_ITEMS
                && matches!(operations.as_slice(), [
                    Operation::AsTarget { out: target, input },
                    Operation::ProposeEvent { kind: vizier_rules::ProposalKind::ZoneMove, inputs },
                ] if input == item && inputs == &vec![*target, *exile, *controller]))));
    }
}

/// Exile the captured created incarnations unless the delayed ability's
/// controller has the city's blessing when this program resolves.
#[must_use]
pub fn captured_set_exile_unless_blessed_program() -> Program {
    let (mut program, controller) = exile_body();
    let blessed = Register::new(6, ValueType::Bool);
    program.required_capabilities.insert(Capability::StateQuery);
    let exile = std::mem::take(&mut program.operations);
    program.operations = vec![
        Operation::Query {
            out: blessed,
            kind: vizier_rules::QueryKind::PlayerHasCitysBlessing,
            inputs: vec![controller],
        },
        Operation::If {
            condition: blessed,
            then_operations: Vec::new(),
            else_operations: exile,
        },
        Operation::Return,
    ];
    program
}

/// Exile the captured created incarnations unless the delayed source is its
/// controller's current Ring-bearer. The source is its retained incarnation;
/// a departed source does not match even if its last-known state was bearer.
#[must_use]
pub fn captured_set_exile_unless_source_ring_bearer_program() -> Program {
    use vizier_rules::{
        IntegerComparison, ObjectPredicate, ObjectStateFact, QueryKind, RegionKind, SelectorKind,
    };

    let (mut program, controller) = exile_body();
    let source = Register::new(6, ValueType::Object);
    let battlefield = Register::new(7, ValueType::Region);
    let source_set = Register::new(8, ValueType::ObjectSet);
    let present = Register::new(9, ValueType::ObjectSet);
    let under_player_control = Register::new(10, ValueType::ObjectSet);
    let bearer = Register::new(11, ValueType::ObjectSet);
    let count = Register::new(12, ValueType::Int);
    let zero = Register::new(13, ValueType::Int);
    let is_bearer = Register::new(14, ValueType::Bool);
    let exile = std::mem::take(&mut program.operations);
    program.parameters.push(source);
    program.operations = vec![
        Operation::ResolveRegion {
            out: battlefield,
            kind: RegionKind::Battlefield,
            owner: None,
        },
        Operation::AsObjectSet {
            out: source_set,
            input: source,
        },
        Operation::Select {
            out: present,
            selector: SelectorKind::ObjectsInSetInRegion,
            inputs: vec![source_set, battlefield],
            maximum: 1,
        },
        Operation::Select {
            out: under_player_control,
            selector: SelectorKind::ObjectsInSetControlledByPlayer,
            inputs: vec![present, controller],
            maximum: 1,
        },
        Operation::SelectMatching {
            out: bearer,
            objects: under_player_control,
            predicate: ObjectPredicate::State(ObjectStateFact::RingBearer),
            inputs: Vec::new(),
            maximum: 1,
        },
        Operation::Query {
            out: count,
            kind: QueryKind::ObjectSetSize,
            inputs: vec![bearer],
        },
        Operation::ConstInt {
            out: zero,
            value: 0,
        },
        Operation::CompareInt {
            out: is_bearer,
            left: count,
            right: zero,
            comparison: IntegerComparison::GreaterThan,
        },
        Operation::If {
            condition: is_bearer,
            then_operations: Vec::new(),
            else_operations: exile,
        },
        Operation::Return,
    ];
    program
}

/// Admit only the complete canonical source Ring-bearer payload.
#[must_use]
pub fn is_captured_set_exile_unless_source_ring_bearer(program: &Program) -> bool {
    static CANONICAL: std::sync::LazyLock<Program> =
        std::sync::LazyLock::new(captured_set_exile_unless_source_ring_bearer_program);
    program == &*CANONICAL
}

/// Admit only the complete canonical conditional payload.
#[must_use]
pub fn is_captured_set_exile_unless_blessed(program: &Program) -> bool {
    static CANONICAL: std::sync::LazyLock<Program> =
        std::sync::LazyLock::new(captured_set_exile_unless_blessed_program);
    program == &*CANONICAL
}

#[cfg(test)]
mod conditional_exile_tests {
    use super::*;
    use vizier_rules::QueryKind;

    #[test]
    fn blessing_is_read_from_delayed_controller_before_the_exact_exile_body() {
        let program = captured_set_exile_unless_blessed_program();
        vizier_rules::verify(&program, &vizier_rules::NativeRegistry::default()).unwrap();
        let mut base = captured_set_exile_program();
        assert_eq!(base.operations.pop(), Some(Operation::Return));
        assert_eq!(program.kind, base.kind);
        assert_eq!(program.parameters, base.parameters);
        assert_eq!(program.captures, base.captures);
        base.required_capabilities.insert(Capability::StateQuery);
        assert_eq!(program.required_capabilities, base.required_capabilities);
        assert_eq!(
            program.operations,
            vec![
                Operation::Query {
                    out: Register::new(6, ValueType::Bool),
                    kind: QueryKind::PlayerHasCitysBlessing,
                    inputs: vec![Register::new(1, ValueType::Player)],
                },
                Operation::If {
                    condition: Register::new(6, ValueType::Bool),
                    then_operations: Vec::new(),
                    else_operations: base.operations,
                },
                Operation::Return,
            ]
        );
        assert!(is_captured_set_exile_unless_blessed(&program));
    }

    #[test]
    fn ring_bearer_checks_live_source_control_and_state_before_exile() {
        use vizier_rules::{
            IntegerComparison, ObjectPredicate, ObjectStateFact, RegionKind, SelectorKind,
        };
        let program = captured_set_exile_unless_source_ring_bearer_program();
        vizier_rules::verify(&program, &vizier_rules::NativeRegistry::default()).unwrap();
        let mut base = captured_set_exile_program();
        assert_eq!(base.operations.pop(), Some(Operation::Return));
        assert_eq!(
            program.parameters,
            [
                Register::new(0, ValueType::ObjectSet),
                Register::new(1, ValueType::Player),
                Register::new(6, ValueType::Object)
            ]
        );
        assert_eq!(
            program.operations,
            vec![
                Operation::ResolveRegion {
                    out: Register::new(7, ValueType::Region),
                    kind: RegionKind::Battlefield,
                    owner: None
                },
                Operation::AsObjectSet {
                    out: Register::new(8, ValueType::ObjectSet),
                    input: Register::new(6, ValueType::Object)
                },
                Operation::Select {
                    out: Register::new(9, ValueType::ObjectSet),
                    selector: SelectorKind::ObjectsInSetInRegion,
                    inputs: vec![
                        Register::new(8, ValueType::ObjectSet),
                        Register::new(7, ValueType::Region)
                    ],
                    maximum: 1
                },
                Operation::Select {
                    out: Register::new(10, ValueType::ObjectSet),
                    selector: SelectorKind::ObjectsInSetControlledByPlayer,
                    inputs: vec![
                        Register::new(9, ValueType::ObjectSet),
                        Register::new(1, ValueType::Player)
                    ],
                    maximum: 1
                },
                Operation::SelectMatching {
                    out: Register::new(11, ValueType::ObjectSet),
                    objects: Register::new(10, ValueType::ObjectSet),
                    predicate: ObjectPredicate::State(ObjectStateFact::RingBearer),
                    inputs: Vec::new(),
                    maximum: 1
                },
                Operation::Query {
                    out: Register::new(12, ValueType::Int),
                    kind: QueryKind::ObjectSetSize,
                    inputs: vec![Register::new(11, ValueType::ObjectSet)]
                },
                Operation::ConstInt {
                    out: Register::new(13, ValueType::Int),
                    value: 0
                },
                Operation::CompareInt {
                    out: Register::new(14, ValueType::Bool),
                    left: Register::new(12, ValueType::Int),
                    right: Register::new(13, ValueType::Int),
                    comparison: IntegerComparison::GreaterThan
                },
                Operation::If {
                    condition: Register::new(14, ValueType::Bool),
                    then_operations: Vec::new(),
                    else_operations: base.operations
                },
                Operation::Return,
            ]
        );
        assert!(is_captured_set_exile_unless_source_ring_bearer(&program));
        assert!(crate::delayed_arrivals::payload(&program));
        let mut malformed = program.clone();
        malformed.operations.swap(2, 3);
        assert!(!is_captured_set_exile_unless_source_ring_bearer(&malformed));
        assert!(!crate::delayed_arrivals::payload(&malformed));
        let mut wrong_state = program.clone();
        if let Operation::SelectMatching { predicate, .. } = &mut wrong_state.operations[4] {
            *predicate = ObjectPredicate::State(ObjectStateFact::OnBattlefield);
        } else {
            panic!("expected state selection");
        }
        assert!(!is_captured_set_exile_unless_source_ring_bearer(
            &wrong_state
        ));
        assert!(!crate::delayed_arrivals::payload(&wrong_state));
        let mut reversed = program;
        if let Operation::If {
            then_operations,
            else_operations,
            ..
        } = &mut reversed.operations[8]
        {
            std::mem::swap(then_operations, else_operations);
        } else {
            panic!("expected conditional");
        }
        assert!(!is_captured_set_exile_unless_source_ring_bearer(&reversed));
        assert!(!crate::delayed_arrivals::payload(&reversed));
    }

    #[test]
    fn admission_rejects_other_bodies_and_malformed_programs() {
        let canonical = captured_set_exile_unless_blessed_program();
        assert!(!is_captured_set_exile_unless_blessed(
            &captured_set_exile_program()
        ));
        let mut reversed = canonical.clone();
        if let Operation::If {
            then_operations,
            else_operations,
            ..
        } = &mut reversed.operations[1]
        {
            std::mem::swap(then_operations, else_operations);
        } else {
            panic!("expected conditional");
        }
        assert!(!is_captured_set_exile_unless_blessed(&reversed));
        let mut wrong_player = canonical.clone();
        if let Operation::Query { inputs, .. } = &mut wrong_player.operations[0] {
            inputs[0] = Register::new(0, ValueType::ObjectSet);
        } else {
            panic!("expected query");
        }
        assert!(!is_captured_set_exile_unless_blessed(&wrong_player));
        let mut extra = canonical.clone();
        extra.operations.push(Operation::Return);
        assert!(!is_captured_set_exile_unless_blessed(&extra));
        let mut wrong_version = canonical;
        wrong_version.version = wrong_version.version.wrapping_add(1);
        assert!(!is_captured_set_exile_unless_blessed(&wrong_version));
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
