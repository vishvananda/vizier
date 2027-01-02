use super::*;

pub(super) fn assert_core_action_contracts() {
    assert_relocation_attachment_tail();
    assert_hand_shuffle_tail();
    crate::attached_creation_contract::tests::attached_creation_keeps_its_operands_and_reflexive_creation_adds_an_ordinal();
    crate::cipher_action_contract::tests::encode_and_cast_copy_have_distinct_resolution_contracts();
    let tags = ActionKind::ALL
        .into_iter()
        .map(ActionKind::tag)
        .collect::<BTreeSet<_>>();

    assert_eq!(tags.len(), ActionKind::ALL.len());
    for kind in ActionKind::ALL {
        assert_eq!(ActionKind::from_tag(kind.tag()), Some(kind));
        if !matches!(
            kind,
            // Cascade resolves for its implicit source spell on the stack.
            ActionKind::Cascade
                // Attached-object actions resolve through their source relation.
                | ActionKind::PhaseOutAttachedObjectUntilNextUntap
                | ActionKind::DetachSource
                | ActionKind::DetachAttachedObject
                | ActionKind::CreateCombatDamagePrevention
                | ActionKind::CreateChosenSourceDamageReflection
                | ActionKind::ChooseEntryCharacteristics
                // These casting choices resolve for their implicit source in exile.
                | ActionKind::MadnessChoice
                // Miracle resolves for the exact revealed hand source capture.
                | ActionKind::MiracleChoice
                | ActionKind::CipherEncode
                | ActionKind::CipherCastCopy
                | ActionKind::ReboundChoice // The prohibition applies to all players, without an operand.
                | ActionKind::MoveHandsToLibraries
                // A resolving spell moves itself.
                | ActionKind::PutResolvingSpellOnLibraryBottom
                | ActionKind::ShuffleResolvingSpellIntoLibrary
                // The random requirement binds its implicit triggering source.
                | ActionKind::RequireSourceAttackAtRandomOpponent
                // Double team duplicates its implicit source.
                | ActionKind::DoubleTeam
                // A repeated process restarts its own program.
                | ActionKind::RepeatProcess
                | ActionKind::ProcessStart
                // Ending the turn names no object or player.
                | ActionKind::EndTheTurn
                | ActionKind::EndCombatPhase
                // Every phased-out creature phases in.
                | ActionKind::PhaseInCreatures
                // The controller of the resolving ability is the player who gives.
                | ActionKind::RecordGivenGift
        ) {
            assert!(!kind.contract().inputs.is_empty(), "{kind:?}");
        }
        assert!(kind.contract().base_work > 0, "{kind:?}");
        // These actions defer item work to their command owner.
        assert_eq!(
            kind.contract().per_item_work == 0,
            matches!(
                kind,
                ActionKind::BoundedPlayerDraws
                    | ActionKind::SampleUncalledCoinsPerObject
                    | ActionKind::MillUntilAndReanimate
            ),
            "{kind:?}",
        );
    }
    assert_eq!(
        ActionKind::PositionAttachedObjectInLibrary
            .contract()
            .inputs,
        &[ValueType::Int]
    );
    assert!(ActionKind::DetachSource.contract().inputs.is_empty());
    assert_eq!(
        ActionKind::DetachSource.contract().suspension,
        ActionSuspension::Never
    );
    let detach_attached = ActionKind::DetachAttachedObject.contract();
    assert!(detach_attached.inputs.is_empty());
    assert_eq!(
        detach_attached.allowed_program_kinds,
        &[ProgramKind::TriggerResolution]
    );
    assert_eq!(detach_attached.suspension, ActionSuspension::Never);
    assert_eq!(ActionKind::from_tag(0), None);
    for (kind, tag) in [
        (ActionKind::PhaseOutAttachedObjectUntilNextUntap, 168),
        (ActionKind::PositionAttachedObjectInLibrary, 169),
        (ActionKind::ProduceColoredMana, 170),
        (ActionKind::DetachSource, 206),
        (ActionKind::DetachAttachedObject, 252),
    ] {
        assert_eq!(kind.tag(), tag);
    }
    {
        let kind = ActionKind::PhaseOutAttachedObjectUntilNextUntap;
        assert!(kind.contract().inputs.is_empty());
        assert_eq!(
            kind.contract().allowed_program_kinds,
            &[ProgramKind::Resolution]
        );
        assert_eq!(kind.contract().suspension, ActionSuspension::Never);
    }
    assert_eq!(
        ActionKind::ProduceColoredMana.contract().inputs,
        &[ValueType::Player, ValueType::Color, ValueType::Int],
    );
}

fn assert_hand_shuffle_tail() {
    use crate::{HandLibraryTransfer, HandShufflePlayers, SelectorKind, hand_shuffle_players};
    let kind = ActionKind::MoveHandsToLibraries;
    let players = Register::new(1, ValueType::PlayerSet);
    let mode = Register::new(2, ValueType::Int);
    let program = |kind_of_program, parameters: Vec<Register>| Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: kind_of_program,
        parameters: parameters.clone(),
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CoreAction(kind),
            Capability::CandidateSelection,
            Capability::ZoneMoveProposal,
            Capability::DrawProposal,
        ]),
        operations: vec![
            Operation::Select {
                out: players,
                selector: SelectorKind::PlayersInTurnOrder,
                inputs: vec![],
                maximum: 1,
            },
            Operation::ConstInt {
                out: mode,
                value: i64::from(HandLibraryTransfer::HandWithRestock.tag()),
            },
            Operation::ApplyAction {
                kind,
                inputs: [players, mode].into_iter().chain(parameters).collect(),
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    };
    let all = program(ProgramKind::Resolution, Vec::new());
    let controller = program(
        ProgramKind::TriggerResolution,
        vec![Register::new(0, ValueType::Player)],
    );
    verify(&all, &NativeRegistry::default()).unwrap();
    verify(&controller, &NativeRegistry::default()).unwrap();
    assert_eq!(hand_shuffle_players(&all), Some(HandShufflePlayers::All));
    assert_eq!(
        hand_shuffle_players(&controller),
        Some(HandShufflePlayers::AbilityController)
    );
    let wrong_type = program(
        ProgramKind::TriggerResolution,
        vec![Register::new(0, ValueType::Int)],
    );
    let too_many = program(
        ProgramKind::TriggerResolution,
        vec![
            Register::new(0, ValueType::Player),
            Register::new(3, ValueType::Player),
        ],
    );
    for invalid in [wrong_type, too_many] {
        assert!(verify(&invalid, &NativeRegistry::default()).is_err());
        assert_eq!(hand_shuffle_players(&invalid), None);
    }
}

#[test]
fn resource_lifetime_tail_preserves_legacy_inputs_and_rejects_invalid_arity() {
    let player = Register::new(0, ValueType::Player);
    let color = Register::new(1, ValueType::Int);
    let amount = Register::new(2, ValueType::Int);
    let lifetime = Register::new(3, ValueType::Int);
    let program = |inputs| Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![player, color, amount, lifetime],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CoreAction(ActionKind::AddResource)]),
        operations: vec![
            Operation::ApplyAction {
                kind: ActionKind::AddResource,
                inputs,
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    };
    for inputs in [
        vec![player, color, amount],
        vec![player, color, amount, lifetime],
    ] {
        verify(&program(inputs), &NativeRegistry::default()).expect("resource contract");
    }
    for inputs in [
        vec![player, color],
        vec![player, color, amount, lifetime, lifetime],
        vec![player, color, amount, player],
    ] {
        assert!(verify(&program(inputs), &NativeRegistry::default()).is_err());
    }
    assert_eq!(ActionKind::AddResource.tag(), 1);
}

fn assert_relocation_attachment_tail() {
    use crate::ProgramAction;
    let kind = ActionKind::RelocateObject;
    let required = kind.contract().inputs;
    let parameters = required
        .iter()
        .chain(kind.optional_inputs())
        .enumerate()
        .map(|(index, value_type)| Register::new(u16::try_from(index).unwrap(), *value_type))
        .collect::<Vec<_>>();
    let program = |inputs| Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: parameters.clone(),
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CoreAction(kind),
            Capability::ZoneMoveProposal,
        ]),
        operations: vec![
            Operation::ApplyAction {
                kind,
                inputs,
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    };
    for count in [required.len(), parameters.len()] {
        verify(
            &program(parameters[..count].to_vec()),
            &NativeRegistry::default(),
        )
        .unwrap();
    }
    for count in [required.len() - 1, required.len() + 1, required.len() + 2] {
        assert!(
            verify(
                &program(parameters[..count].to_vec()),
                &NativeRegistry::default()
            )
            .is_err()
        );
    }
    let mut too_long = parameters.clone();
    too_long.push(parameters[0]);
    assert!(verify(&program(too_long), &NativeRegistry::default()).is_err());
    for index in required.len()..parameters.len() {
        let mut inputs = parameters.clone();
        inputs[index] = parameters[0];
        assert!(verify(&program(inputs), &NativeRegistry::default()).is_err());
    }
    assert_eq!(
        kind.optional_inputs(),
        &[ValueType::Object, ValueType::ObjectSet, ValueType::Player]
    );
}

/// A copy can name its new-target rule without a controller or exceptions.
#[test]
fn a_stack_copy_states_the_first_optional_operands_alone() {
    use crate::ProgramAction;
    let kind = ActionKind::CopyStackObject;
    let contract = kind.contract();
    let parameters = contract
        .inputs
        .iter()
        .chain(kind.optional_inputs())
        .enumerate()
        .map(|(index, value_type)| Register::new(u16::try_from(index).unwrap(), *value_type))
        .collect::<Vec<_>>();
    let program = |inputs| Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: parameters.clone(),
        captures: Vec::new(),
        required_capabilities: contract
            .required_capabilities
            .iter()
            .copied()
            .chain([Capability::CoreAction(kind)])
            .collect(),
        operations: vec![
            Operation::ApplyAction {
                kind,
                inputs,
                continuation_slot: Some(0),
                item_bound: crate::MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Return,
        ],
    };
    let accepted = |inputs| verify(&program(inputs), &NativeRegistry::default()).is_ok();
    for count in contract.inputs.len()..=parameters.len() {
        assert!(accepted(parameters[..count].to_vec()), "{count} operands");
    }
    assert!(!accepted(parameters[..contract.inputs.len() - 1].to_vec()));
    let mut too_long = parameters.clone();
    too_long.push(parameters[0]);
    assert!(!accepted(too_long));
    // The controller cannot stand in the place of the new-target rule.
    let mut skipped = parameters[..contract.inputs.len()].to_vec();
    skipped.push(parameters[contract.inputs.len() + 1]);
    assert!(!accepted(skipped));
}
