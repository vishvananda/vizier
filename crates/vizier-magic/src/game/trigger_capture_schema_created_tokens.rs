//! The objects that one resolution created, or took as a set, and handed to
//! its delayed trigger (603.7c). The recipient learns a list of public
//! objects, one per member.
#![forbid(clippy::wildcard_enum_match_arm)]
use crate::state::TypedValue;
use vizier_content_magic::{
    AbilityDefinition, AbilityKind, AbilityLinkRole, DefinitionCatalog, TriggerEventKind,
};
use vizier_rules::{
    ActionKind, CREATED_OBJECTS_CAPTURE, MAXIMUM_BOUNDED_ITEMS, Operation,
    PERFORMED_ENTRIES_CAPTURE, Program, ProposalKind, Register, SCHEDULED_SET_CAPTURE, ValueType,
};

pub(in crate::game) fn valid<O, C>(
    ability: &AbilityDefinition,
    catalog: &DefinitionCatalog,
    values: &[TypedValue<O, C>],
) -> bool {
    let Some(producer) = catalog
        .linked_ability_with_role(ability.id, AbilityLinkRole::LinkedReference)
        .and_then(|id| catalog.ability(id))
    else {
        return false;
    };
    let Some(child) = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
    else {
        return false;
    };
    let conditional = conditional_exile(child);
    catalog.ability(ability.id) == Some(ability)
        && ability.kind == AbilityKind::Triggered
        && ability.trigger.as_ref().is_some_and(|trigger| {
            trigger.event == TriggerEventKind::StepOrPhase && trigger.step.is_some()
        })
        && catalog.linked_ability_pair(producer.id) == Some(ability.id)
        && producer
            .programs
            .resolution
            .into_iter()
            .chain(
                producer
                    .mode_choice
                    .iter()
                    .flat_map(|choice| choice.modes.iter().map(|mode| mode.program)),
            )
            .filter_map(|id| catalog.program(id))
            .any(|program| {
                schedules_created_tokens(program)
                    && (!conditional || single_receipt(&program.operations))
            })
        && payload(child)
        // A replacement can create no token. The trigger then follows none.
        && values.len() <= usize::from(MAXIMUM_BOUNDED_ITEMS)
        && values.iter().all(|value| match value {
            TypedValue::Object(_) => true,
            TypedValue::AbilityDefinition(_)
            | TypedValue::BasicLandType(_)
            | TypedValue::Bool(_)
            | TypedValue::CardDefinition(_)
            | TypedValue::CardName(_)
            | TypedValue::Color(_)
            | TypedValue::Component(_)
            | TypedValue::Integer(_)
            | TypedValue::KeywordAbility(_)
            | TypedValue::Player(_)
            | TypedValue::CreatureType(_)
            | TypedValue::CardType(_)
            | TypedValue::Rule(_) => false,
        })
}

pub(in crate::game) fn payload(program: &Program) -> bool {
    *program == vizier_content_magic::captured_set_exile_program()
        || conditional_exile(program)
        || *program == vizier_content_magic::mobilize_program::sacrifice_program()
        || vizier_content_magic::is_captured_set_destroy(program)
}

fn conditional_exile(program: &Program) -> bool {
    vizier_content_magic::is_captured_set_exile_unless_blessed(program)
        || vizier_content_magic::is_captured_set_exile_unless_source_ring_bearer(program)
}

/// These conditional programs follow the receipt of exactly one creation.
/// A paid branch can contain that creation and its schedule. A simultaneous
/// group commits together and does not identify a separate result per member.
fn single_receipt(block: &[Operation]) -> bool {
    let mut makers = block.iter().enumerate().filter(|(_, op)| creates(op));
    let Some((index, maker)) = makers.next() else {
        return false;
    };
    if makers.next().is_some() {
        return false;
    }
    if let Operation::If {
        then_operations,
        else_operations,
        ..
    } = maker
    {
        return if then_operations.iter().any(creates) {
            !else_operations.iter().any(creates) && single_receipt(then_operations)
        } else {
            single_receipt(else_operations)
        };
    }
    let Operation::ProposeEventWithResult {
        out,
        kind: ProposalKind::CreateToken | ProposalKind::CreateTokenCopy,
        ..
    } = maker
    else {
        return false;
    };
    let mut rest = block[index + 1..].iter();
    let Some(Operation::Capture { value, .. }) =
        rest.find(|op| captures_tag(op, CREATED_OBJECTS_CAPTURE))
    else {
        return false;
    };
    value == out
        && rest.any(|op| {
            matches!(
                op,
                Operation::ApplyAction {
                    kind: ActionKind::ScheduleProgram,
                    ..
                }
            )
        })
}

/// The capture names what a creation of the same program made, and a schedule
/// follows it. That is the result of the creation, or the new entries of this
/// resolution when several instructions or visits create.
pub(in crate::game) fn schedules_created_tokens(program: &Program) -> bool {
    // ScheduleProgram prefers a separately captured scheduled set over the
    // created set. Do not claim a created receipt in that case.
    !program
        .operations
        .iter()
        .any(|op| captures_tag(op, SCHEDULED_SET_CAPTURE))
        && block_schedules(program, &program.operations)
}

/// Whether this block, or a block inside it such as an "if you do", captures
/// what it created and schedules an ability for it.
fn block_schedules(program: &Program, operations: &[Operation]) -> bool {
    operations.iter().any(|operation| {
        vizier_rules::register_flow::blocks(operation)
            .into_iter()
            .any(|block| block_schedules(program, block))
    }) || operations
        .iter()
        .enumerate()
        .find_map(|(index, operation)| {
            if let Operation::Capture {
                capture_tag: CREATED_OBJECTS_CAPTURE,
                value,
            } = operation
            {
                Some((index, *value))
            } else {
                None
            }
        })
        .is_some_and(|(index, captured)| {
            let (before, after) = operations.split_at(index);
            (before.iter().any(|operation| {
                matches!(
                    operation,
                    Operation::ProposeEventWithResult {
                        out,
                        kind: ProposalKind::CreateToken | ProposalKind::CreateTokenCopy,
                        ..
                    } if *out == captured
                )
            }) || before.iter().any(creates) && new_entries(before, captured)
                || before.iter().any(|operation| visits(operation, captured)))
                && after
                    .iter()
                    .skip(1)
                    .take_while(|operation| !captures_tag(operation, CREATED_OBJECTS_CAPTURE))
                    .any(|operation| {
                        matches!(
                            operation,
                            Operation::ApplyAction {
                                kind: ActionKind::ScheduleProgram,
                                inputs,
                                ..
                            } if matches!(inputs.as_slice(), [ability, boundary]
                                if ability.value_type == ValueType::Ability
                                    && boundary.value_type == ValueType::ScheduleBoundary
                                    && program.parameters.contains(ability))
                        )
                    })
        })
}

/// A nested capture can replace the value before the schedule runs.
fn captures_tag(operation: &Operation, tag: u16) -> bool {
    matches!(operation, Operation::Capture { capture_tag, .. } if *capture_tag == tag)
        || vizier_rules::register_flow::blocks(operation)
            .into_iter()
            .any(|block| block.iter().any(|inner| captures_tag(inner, tag)))
}

/// Whether the operation, or one in its blocks, acts on each member of the
/// set: the program then took that set, and "those" objects are its members.
fn visits(operation: &Operation, set: Register) -> bool {
    matches!(operation, Operation::ForEach { collection, .. } if *collection == set)
        || vizier_rules::register_flow::blocks(operation)
            .into_iter()
            .any(|block| block.iter().any(|inner| visits(inner, set)))
}

/// Whether the operation, or one in its blocks, creates a token.
fn creates(operation: &Operation) -> bool {
    matches!(
        operation,
        Operation::ProposeEvent {
            kind: ProposalKind::CreateToken | ProposalKind::CreateTokenCopy,
            ..
        } | Operation::ProposeEventWithResult {
            kind: ProposalKind::CreateToken | ProposalKind::CreateTokenCopy,
            ..
        }
    ) || vizier_rules::register_flow::blocks(operation)
        .into_iter()
        .any(|block| block.iter().any(creates))
}

/// Whether the register holds the entries that a read of the running total
/// gives after an earlier one.
fn new_entries(before: &[Operation], captured: Register) -> bool {
    before.iter().any(|operation| {
        matches!(operation, Operation::SelectMatching { out, objects, .. }
            if *out == captured
                && before.iter().any(|load| matches!(load,
                    Operation::LoadCapture { out, capture_tag: PERFORMED_ENTRIES_CAPTURE }
                        if out == objects)))
    })
}

#[cfg(test)]
mod tests {
    use super::{payload, schedules_created_tokens};
    use std::collections::BTreeSet;
    use vizier_rules::{
        ActionKind, CREATED_OBJECTS_CAPTURE, Operation, Program, ProgramKind, ProposalKind,
        Register, SCHEDULED_SET_CAPTURE, ValueType,
    };

    fn producer() -> Program {
        let objects = Register::new(0, ValueType::ObjectSet);
        let ability = Register::new(1, ValueType::Ability);
        let boundary = Register::new(2, ValueType::ScheduleBoundary);
        Program {
            version: vizier_rules::IR_VERSION,
            continuation_version: vizier_rules::CONTINUATION_VERSION,
            kind: ProgramKind::TriggerResolution,
            parameters: vec![ability],
            captures: Vec::new(),
            required_capabilities: BTreeSet::new(),
            operations: vec![
                Operation::ProposeEventWithResult {
                    out: objects,
                    kind: ProposalKind::CreateToken,
                    inputs: Vec::new(),
                },
                Operation::Capture {
                    capture_tag: CREATED_OBJECTS_CAPTURE,
                    value: objects,
                },
                Operation::ApplyAction {
                    kind: ActionKind::ScheduleProgram,
                    inputs: vec![ability, boundary],
                    continuation_slot: None,
                    item_bound: 1,
                },
            ],
        }
    }

    #[test]
    fn conditional_created_set_payloads_require_exact_programs() {
        for program in [
            vizier_content_magic::captured_set_exile_unless_blessed_program(),
            vizier_content_magic::captured_set_exile_unless_source_ring_bearer_program(),
        ] {
            assert!(payload(&program));
            let mut missing = program.clone();
            missing.operations.pop().expect("conditional operation");
            assert!(!payload(&missing));
            let mut extra = program.clone();
            extra.operations.push(program.operations[0].clone());
            assert!(!payload(&extra));
        }
        assert!(payload(&vizier_content_magic::captured_set_exile_program()));
        assert!(payload(
            &vizier_content_magic::mobilize_program::sacrifice_program()
        ));
    }

    #[test]
    fn scheduled_creation_requires_the_producer_ability_and_its_receipt() {
        let original = producer();
        assert!(schedules_created_tokens(&original));

        let mut foreign_ability = original.clone();
        if let Operation::ApplyAction { inputs, .. } = &mut foreign_ability.operations[2] {
            inputs[0] = Register::new(3, ValueType::Ability);
        } else {
            panic!("schedule");
        }
        assert!(!schedules_created_tokens(&foreign_ability));

        let mut different_receipt = original.clone();
        if let Operation::Capture { value, .. } = &mut different_receipt.operations[1] {
            *value = Register::new(3, ValueType::ObjectSet);
        } else {
            panic!("capture");
        }
        assert!(!schedules_created_tokens(&different_receipt));

        let mut overwritten = original.clone();
        overwritten.operations.insert(
            2,
            Operation::Capture {
                capture_tag: CREATED_OBJECTS_CAPTURE,
                value: Register::new(3, ValueType::ObjectSet),
            },
        );
        assert!(!schedules_created_tokens(&overwritten));

        let mut foreign_set = original;
        foreign_set.operations.insert(
            0,
            Operation::Capture {
                capture_tag: SCHEDULED_SET_CAPTURE,
                value: Register::new(3, ValueType::ObjectSet),
            },
        );
        assert!(!schedules_created_tokens(&foreign_set));
    }
    #[test]
    fn conditional_exile_requires_one_individually_committed_creation() {
        let direct = producer().operations;
        assert!(super::single_receipt(&direct));
        let paid = Operation::If {
            condition: Register::new(4, ValueType::Bool),
            then_operations: direct.clone(),
            else_operations: Vec::new(),
        };
        assert!(super::single_receipt(&[paid]));
        let group = Operation::Simultaneous {
            maximum: 1,
            operations: direct.clone(),
        };
        assert!(!super::single_receipt(&[group]));
        let mut foreign = direct;
        let Operation::Capture { value, .. } = &mut foreign[1] else {
            panic!("missing capture")
        };
        *value = Register::new(5, ValueType::ObjectSet);
        assert!(!super::single_receipt(&foreign));
    }

    #[test]
    fn distinct_creation_results_have_no_separate_payload_receipt_identity() {
        let mut program = producer();
        let second = Register::new(3, ValueType::ObjectSet);
        program.operations.insert(
            1,
            Operation::ProposeEventWithResult {
                out: second,
                kind: ProposalKind::CreateTokenCopy,
                inputs: Vec::new(),
            },
        );
        assert!(schedules_created_tokens(&program));
        assert!(!super::single_receipt(&program.operations));
        if let Operation::Capture { value, .. } = &mut program.operations[2] {
            *value = second;
        } else {
            panic!("capture");
        }
        // The IR associates the payload with the capture, but carries no
        // independent receipt identity against which either result can be checked.
        assert!(schedules_created_tokens(&program));
    }

    #[test]
    fn created_receipt_admission_requires_the_linked_payload_and_public_objects() {
        use super::valid;
        use crate::state::TypedValue;

        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000007381","name":"Created Receipt Control","layout":"normal","mana_cost":"{2}{W}","type_line":"Sorcery","oracle_text":"Create three 2/2 white Knight creature tokens. Exile them at the beginning of the next cleanup step."}
{"oracle_id":"00000000-0000-4000-8000-000000007382","name":"Unrelated Payload Control","layout":"normal","mana_cost":"{1}{W}","type_line":"Sorcery","oracle_text":"You gain 3 life."}"#;
        let pack = crate::CardPack::from_json_lines(source).expect("compiled controls");
        let producer = pack.abilities(pack.id_for_name("Created Receipt Control").unwrap())[0];
        let catalog = pack.catalog();
        let program = catalog
            .program(producer.programs.resolution.unwrap())
            .unwrap();
        assert!(schedules_created_tokens(program));
        let mut wrong_schedule = program.clone();
        let schedule = wrong_schedule
            .operations
            .iter_mut()
            .find(|operation| {
                matches!(
                    operation,
                    Operation::ApplyAction {
                        kind: ActionKind::ScheduleProgram,
                        ..
                    }
                )
            })
            .expect("schedule");
        if let Operation::ApplyAction { inputs, .. } = schedule {
            inputs[0] = Register::new(u16::MAX, ValueType::Ability);
        }
        assert!(!schedules_created_tokens(&wrong_schedule));
        let mut wrong_receipt = program.clone();
        let capture = wrong_receipt
            .operations
            .iter_mut()
            .find(|operation| {
                matches!(
                    operation,
                    Operation::Capture {
                        capture_tag: CREATED_OBJECTS_CAPTURE,
                        ..
                    }
                )
            })
            .expect("created receipt");
        if let Operation::Capture { value, .. } = capture {
            *value = Register::new(u16::MAX, ValueType::ObjectSet);
        }
        assert!(!schedules_created_tokens(&wrong_receipt));
        let child = catalog
            .ability(
                catalog
                    .linked_ability_pair(producer.id)
                    .expect("linked payload"),
            )
            .expect("payload definition");
        let objects = [TypedValue::<(), ()>::Object(())];
        assert!(valid(child, catalog, &objects));
        assert!(valid(child, catalog, &[] as &[TypedValue<(), ()>]));
        assert!(!valid(
            child,
            catalog,
            &[TypedValue::<(), ()>::Integer(1.into())]
        ));
        let excessive = vec![
            TypedValue::<(), ()>::Object(());
            usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS) + 1
        ];
        assert!(!valid(child, catalog, &excessive));

        let foreign = pack.abilities(pack.id_for_name("Unrelated Payload Control").unwrap())[0];
        assert!(!valid(foreign, catalog, &objects));
        let mut forged = child.clone();
        forged.programs.resolution = foreign.programs.resolution;
        assert!(!valid(&forged, catalog, &objects));
    }
}
