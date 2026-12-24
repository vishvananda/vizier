//! Admit the revealed-discard owner and its two source-bound continuation tails.
use vizier_content_magic::{
    AbilityDefinition, AbilityKind, PermanentType, ProgramId, TargetPredicate,
};
use vizier_rules::{
    ActionKind, Operation, Program, ProgramInvocations, ProgramKind, RegionKind, ValueType,
};

pub(super) fn supports(
    definition: &AbilityDefinition,
    id: ProgramId,
    program: &Program,
    invocations: &ProgramInvocations,
) -> Option<bool> {
    if invocations
        .actions
        .iter()
        .any(|action| action.kind == ActionKind::RevealHandSpellDiscardByChooser)
    {
        // The whole-card guard in resolution_evaluation_admission remains in
        // force until modal replacement and recipient proofs have passed.
        return Some(positive_mode_shape(definition, id, program));
    }
    if !invocations
        .actions
        .iter()
        .any(|action| action.kind == ActionKind::RevealHandDiscardByChooser)
    {
        return None;
    }
    let targets = if let Some(choice) = &definition.mode_choice {
        if choice.minimum != 1 || choice.maximum != 1 {
            return Some(false);
        }
        let Some(mode) = choice.modes.iter().find(|mode| mode.program == id) else {
            return Some(false);
        };
        &mode.targets
    } else {
        if definition.programs.resolution != Some(id) {
            return Some(false);
        }
        &definition.targets
    };
    Some(
        definition.kind != AbilityKind::Static
            && (definition.activation.is_some() == (definition.kind == AbilityKind::Activated))
            && definition.resolution_sacrifice.is_none()
            && definition.resolution_payment.is_none()
            && definition.resolution_number_choice.is_none()
            && definition.resolution_subgame.is_none()
            && targets.len() == 1
            && targets[0].predicate == TargetPredicate::OpponentPlayer
            && program.kind
                == if definition.kind == AbilityKind::Triggered {
                    ProgramKind::TriggerResolution
                } else {
                    ProgramKind::Resolution
                }
            && shape(definition, program),
    )
}

/// Closed mode-local owner for a single chosen opponent's revealed spell.
/// This only describes the typed program; a separate gate still refuses it.
fn positive_mode_shape(definition: &AbilityDefinition, id: ProgramId, program: &Program) -> bool {
    let Some(choice) = definition.mode_choice.as_ref() else {
        return false;
    };
    let mut modes = choice.modes.iter().filter(|mode| mode.program == id);
    let Some(mode) = modes.next() else {
        return false;
    };
    if modes.next().is_some() {
        return false;
    }
    definition.kind == AbilityKind::Spell
        && definition.activation.is_none()
        && definition.resolution_sacrifice.is_none()
        && definition.resolution_payment.is_none()
        && definition.resolution_number_choice.is_none()
        && definition.resolution_subgame.is_none()
        && mode.resolution_object_choice.is_none()
        && mode.targets.len() == 1
        && mode.targets[0].predicate == TargetPredicate::OpponentPlayer
        && mode.targets[0].minimum == 1
        && mode.targets[0].maximum == 1
        && positive_program_shape(program)
}

fn positive_program_shape(program: &Program) -> bool {
    let [player, chooser] = program.parameters.as_slice() else {
        return false;
    };
    if player.value_type != ValueType::Player
        || chooser.value_type != ValueType::Player
        || program.kind != ProgramKind::Resolution
        || !program.captures.is_empty()
    {
        return false;
    }
    let [
        Operation::ValidateTarget {
            target,
            target_spec: 1,
        },
        Operation::ConstInt {
            out: count,
            value: 1,
        },
        Operation::ConstInt { out: filter, value },
        Operation::ApplyAction {
            kind: ActionKind::RevealHandSpellDiscardByChooser,
            inputs,
            continuation_slot: Some(0),
            item_bound,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return false;
    };
    target == player
        && vizier_rules::RevealedHandSpellTypes::from_operand(*value).is_some()
        && inputs.as_slice() == [*player, *chooser, *count, *filter]
        && *item_bound == vizier_rules::MAXIMUM_BOUNDED_ITEMS
}

fn shape(definition: &AbilityDefinition, program: &Program) -> bool {
    let [player, chooser] = program.parameters.as_slice() else {
        return false;
    };
    if player.value_type != ValueType::Player || chooser.value_type != ValueType::Player {
        return false;
    }
    let operations = if definition.kind == AbilityKind::Triggered {
        let [capture] = program.captures.as_slice() else {
            return false;
        };
        let Some(Operation::Capture { capture_tag, value }) = program.operations.first() else {
            return false;
        };
        if capture.kind != vizier_rules::CaptureKind::ControllerAtCreation
            || capture.value_type != ValueType::Player
            || *capture_tag != capture.tag
            || value != chooser
        {
            return false;
        }
        &program.operations[1..]
    } else {
        if !program.captures.is_empty() {
            return false;
        }
        program.operations.as_slice()
    };
    let [
        Operation::ValidateTarget {
            target,
            target_spec: 1,
        },
        Operation::ConstInt {
            out: count,
            value: 1,
        },
        Operation::ConstInt {
            out: excluded,
            value: mask,
        },
        Operation::ApplyAction {
            kind: ActionKind::RevealHandDiscardByChooser,
            inputs,
            continuation_slot: Some(0),
            ..
        },
        tail @ ..,
    ] = operations
    else {
        return false;
    };
    if target != player
        || *mask != i64::from(PermanentType::Land.runtime_bit())
        || inputs.as_slice() != [*player, *chooser, *count, *excluded]
    {
        return false;
    }
    match tail {
        [Operation::Return] => definition.resolution_object_choice.is_none(),
        [
            Operation::ConstInt { out: amount, value },
            Operation::ConstSubtype { out: subtype, .. },
            Operation::ApplyAction {
                kind: ActionKind::Amass,
                inputs,
                continuation_slot: None,
                ..
            },
            Operation::Return,
        ] => {
            *value > 0
                && definition.resolution_object_choice.is_some()
                && inputs.as_slice() == [*chooser, *amount, *subtype]
        }
        [
            Operation::ResolveRegion {
                out: library,
                kind: RegionKind::Library,
                owner: Some(library_owner),
            },
            Operation::ResolveRegion {
                out: graveyard,
                kind: RegionKind::Graveyard,
                owner: Some(graveyard_owner),
            },
            Operation::ConstInt { out: amount, value },
            Operation::ApplyAction {
                kind: ActionKind::InspectLibraryTop,
                inputs: inspect,
                continuation_slot: None,
                ..
            },
            Operation::ApplyAction {
                kind: ActionKind::ReorderRegionTop,
                inputs: reorder,
                continuation_slot: Some(1),
                ..
            },
            Operation::Return,
        ] => {
            *value > 0
                && *value <= i64::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)
                && definition.resolution_object_choice.is_none()
                && library_owner == chooser
                && graveyard_owner == chooser
                && inspect.as_slice() == [*chooser, *chooser, *amount]
                && reorder.as_slice() == [*chooser, *library, *amount, *graveyard]
        }
        _ => false,
    }
}

#[cfg(test)]
pub(in crate::game) mod tests {
    fn one_action_program() -> vizier_rules::Program {
        use vizier_rules::{ActionKind, Operation, Register, ValueType};
        let player = Register::new(0, ValueType::Player);
        let chooser = Register::new(1, ValueType::Player);
        let count = Register::new(2, ValueType::Int);
        let excluded = Register::new(3, ValueType::Int);
        vizier_rules::Program {
            version: vizier_rules::IR_VERSION,
            continuation_version: vizier_rules::CONTINUATION_VERSION,
            kind: vizier_rules::ProgramKind::Resolution,
            parameters: vec![player, chooser],
            captures: Vec::new(),
            required_capabilities: std::collections::BTreeSet::new(),
            operations: vec![
                Operation::ValidateTarget {
                    target: player,
                    target_spec: 1,
                },
                Operation::ConstInt {
                    out: count,
                    value: 1,
                },
                Operation::ConstInt {
                    out: excluded,
                    value: i64::from(vizier_content_magic::PermanentType::Land.runtime_bit()),
                },
                Operation::ApplyAction {
                    kind: ActionKind::RevealHandDiscardByChooser,
                    inputs: vec![player, chooser, count, excluded],
                    continuation_slot: Some(0),
                    item_bound: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
                },
                Operation::Return,
            ],
        }
    }

    pub(in crate::game) fn revealed_discard_admission_refuses_an_unowned_tail_or_count() {
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000009981","name":"Generic Admitted Discard","layout":"normal","mana_cost":"{0}","type_line":"Sorcery","oracle_text":"Target opponent reveals their hand. You choose a nonland card from it. That player discards that card."}"#;
        let pack = crate::CardPack::from_json_lines(source).unwrap();
        let definition = &pack.catalog().abilities[0];
        let id = definition.programs.resolution.unwrap();
        // The grammar compiler lowers this text to generic instructions. State
        // here the one-action form that this admission guards.
        let program = &one_action_program();
        assert_eq!(
            super::supports(
                definition,
                id,
                program,
                &vizier_rules::inspect_invocations(program)
            ),
            Some(true)
        );
        let mut altered = program.clone();
        let vizier_rules::Operation::ConstInt { value, .. } = &mut altered.operations[1] else {
            panic!("discard count")
        };
        *value = 2;
        assert_eq!(
            super::supports(
                definition,
                id,
                &altered,
                &vizier_rules::inspect_invocations(&altered)
            ),
            Some(false)
        );
        let mut altered = program.clone();
        altered.operations.insert(
            altered.operations.len() - 1,
            vizier_rules::Operation::ApplyAction {
                kind: vizier_rules::ActionKind::GrantExtraTurn,
                inputs: vec![program.parameters[1]],
                continuation_slot: None,
                item_bound: 1,
            },
        );
        assert_eq!(
            super::supports(
                definition,
                id,
                &altered,
                &vizier_rules::inspect_invocations(&altered)
            ),
            Some(false)
        );
    }
}

#[cfg(test)]
mod positive_mode_shape_tests {
    use vizier_rules::{ActionKind, Operation, Program, ProgramKind, Register, ValueType};

    fn program() -> Program {
        let player = Register::new(0, ValueType::Player);
        let chooser = Register::new(1, ValueType::Player);
        let count = Register::new(2, ValueType::Int);
        let filter = Register::new(3, ValueType::Int);
        Program {
            version: vizier_rules::IR_VERSION,
            continuation_version: vizier_rules::CONTINUATION_VERSION,
            kind: ProgramKind::Resolution,
            parameters: vec![player, chooser],
            captures: vec![],
            required_capabilities: std::collections::BTreeSet::new(),
            operations: vec![
                Operation::ValidateTarget {
                    target: player,
                    target_spec: 1,
                },
                Operation::ConstInt {
                    out: count,
                    value: 1,
                },
                Operation::ConstInt {
                    out: filter,
                    value: vizier_rules::RevealedHandSpellTypes::InstantOrSorcery.operand(),
                },
                Operation::ApplyAction {
                    kind: ActionKind::RevealHandSpellDiscardByChooser,
                    inputs: vec![player, chooser, count, filter],
                    continuation_slot: Some(0),
                    item_bound: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
                },
                Operation::Return,
            ],
        }
    }

    #[test]
    fn bounded_spell_discard_requires_exact_target_filter_and_continuation() {
        let original = program();
        assert!(super::positive_program_shape(&original));
        let mut wrong = original.clone();
        if let Operation::ConstInt { value, .. } = &mut wrong.operations[2] {
            *value = 0;
        } else {
            panic!("filter");
        }
        assert!(!super::positive_program_shape(&wrong));
        let mut wrong = original.clone();
        if let Operation::ValidateTarget { target_spec, .. } = &mut wrong.operations[0] {
            *target_spec = 2;
        } else {
            panic!("target");
        }
        assert!(!super::positive_program_shape(&wrong));
        let mut wrong = original;
        if let Operation::ApplyAction {
            continuation_slot, ..
        } = &mut wrong.operations[3]
        {
            *continuation_slot = None;
        } else {
            panic!("continuation");
        }
        assert!(!super::positive_program_shape(&wrong));
    }
}
