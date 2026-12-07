use super::*;
use vizier_rules::{ActionKind, IterationAuthority, RegionKind, SelectorKind};

fn group_pack() -> CardPack {
    let original = targets::target_pack();
    let mut catalog = original.catalog().clone();
    let card = original.id_for_oracle(targets::TARGET_SPELL).unwrap();
    let definition = original.abilities(card)[0].id;
    let ability = &mut catalog.abilities[usize::try_from(definition.index()).unwrap()];
    let second = ability.targets[0].clone();
    ability.targets[0].minimum = 2;
    ability.targets[0].maximum = 2;
    ability.targets.push(second);
    let program = ability.primary_program().unwrap();
    group_program(&mut catalog.programs[usize::try_from(program.index()).unwrap()]);
    let hash = catalog.canonical_hash();
    CardPack::from_compiled_catalog(catalog, original.ruleset().clone(), hash)
        .expect("admit grouped targets before creating the match")
}

fn group_program(program: &mut vizier_rules::Program) {
    let ability = Register::new(0, ValueType::Ability);
    let player = Register::new(1, ValueType::Player);
    let first_index = Register::new(2, ValueType::Int);
    let first = Register::new(3, ValueType::TargetSet);
    let second_index = Register::new(4, ValueType::Int);
    let second = Register::new(5, ValueType::TargetSet);
    let zero = Register::new(6, ValueType::Int);
    let gain = Register::new(7, ValueType::Bool);
    let exile = Register::new(8, ValueType::Region);
    let hand = Register::new(9, ValueType::Region);
    let first_item = Register::new(10, ValueType::Target);
    let second_item = Register::new(11, ValueType::Target);
    let amount = Register::new(12, ValueType::Int);
    // Consume the three declared target parameters before binding the controller.
    // The selectors below independently filter the retained target groups.
    program.parameters = vec![
        ability,
        Register::new(13, ValueType::Target),
        Register::new(14, ValueType::Target),
        Register::new(15, ValueType::Target),
        player,
    ];
    program.captures.clear();
    program.required_capabilities = [
        Capability::CandidateSelection,
        Capability::RegionQuery,
        Capability::ZoneMoveProposal,
        Capability::LifeChangeProposal,
        Capability::PlayerDecision,
        Capability::CoreAction(ActionKind::CreateChosenSourceDamagePrevention),
    ]
    .into();
    program.operations = vec![
        Operation::ConstInt {
            out: first_index,
            value: 1,
        },
        Operation::Select {
            out: first,
            selector: SelectorKind::LegalTargetsInGroup,
            inputs: vec![ability, first_index],
            maximum: 2,
        },
        Operation::ConstInt {
            out: second_index,
            value: 2,
        },
        Operation::Select {
            out: second,
            selector: SelectorKind::LegalTargetsInGroup,
            inputs: vec![ability, second_index],
            maximum: 1,
        },
        Operation::ConstInt {
            out: zero,
            value: 0,
        },
        Operation::ConstBool {
            out: gain,
            value: false,
        },
        Operation::ApplyAction {
            kind: ActionKind::CreateChosenSourceDamagePrevention,
            inputs: vec![zero, zero, gain],
            continuation_slot: Some(0),
            item_bound: 4,
        },
        Operation::ResolveRegion {
            out: exile,
            kind: RegionKind::Exile,
            owner: None,
        },
        Operation::ResolveRegion {
            out: hand,
            kind: RegionKind::Hand,
            owner: Some(player),
        },
        Operation::ForEach {
            collection: first,
            item: first_item,
            maximum: 2,
            authority: IterationAuthority::FiniteCollection,
            operations: vec![Operation::ProposeEvent {
                kind: ProposalKind::ZoneMove,
                inputs: vec![first_item, exile, player],
            }],
        },
        Operation::ForEach {
            collection: second,
            item: second_item,
            maximum: 1,
            authority: IterationAuthority::FiniteCollection,
            operations: vec![Operation::ProposeEvent {
                kind: ProposalKind::ZoneMove,
                inputs: vec![second_item, hand, player],
            }],
        },
        Operation::ConstInt {
            out: amount,
            value: 3,
        },
        Operation::ProposeEvent {
            kind: ProposalKind::LifeChange,
            inputs: vec![player, amount],
        },
        Operation::Return,
    ];
}

fn ready(removed: usize) -> (MagicEngine, u64, [ObjectId; 3]) {
    let pack = group_pack();
    let cards = [targets::TARGET_DEVICE, LIBRARY, FODDER].map(|id| pack.id_for_oracle(id).unwrap());
    let spell = pack.id_for_oracle(targets::TARGET_SPELL).unwrap();
    let destroy = pack.id_for_oracle(targets::REMOVER).unwrap();
    let mut deck = vec![cards[2]; 2];
    deck.extend([destroy; 3]);
    deck.push(spell);
    deck.extend(cards);
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId([6; 16]),
        [31; 32],
        pack,
        [(PlayerId(1), deck), (PlayerId(2), vec![cards[2]; 9])],
        7,
    )
    .unwrap();
    let mut next = 1;
    for definition in cards {
        let card = object(&engine, definition, ZoneKind::Hand);
        commit_test_command(
            &mut engine,
            &mut next,
            PlayerId(1),
            MagicCommand::CastSpell { object: card },
        );
        for player in [PlayerId(1), PlayerId(2)] {
            commit_test_command(&mut engine, &mut next, player, MagicCommand::PassPriority);
        }
    }
    let selected = cards.map(|card| object(&engine, card, ZoneKind::Battlefield));
    let spell = object(&engine, spell, ZoneKind::Hand);
    let outcome = engine.submit(
        player_meta(&engine, PlayerId(1), next),
        MagicCommand::CastSpell { object: spell },
    );
    let MagicOutcome::Suspended(decision) = outcome else {
        panic!("group declarations: {outcome:?}")
    };
    assert_eq!(decision.groups.len(), 2);
    let groups = vec![
        vizier_magic::TargetSelection {
            group_id: decision.groups[0].id,
            targets: selected[..2]
                .iter()
                .copied()
                .map(vizier_magic::Target::Object)
                .collect(),
            divisions: vec![],
        },
        vizier_magic::TargetSelection {
            group_id: decision.groups[1].id,
            targets: vec![vizier_magic::Target::Object(selected[2])],
            divisions: vec![],
        },
    ];
    commit_test_command(
        &mut engine,
        &mut next,
        PlayerId(1),
        MagicCommand::ChooseTargets {
            decision_id: decision.id,
            decision_revision: decision.expected_revision,
            groups,
        },
    );
    for target in selected.iter().take(removed) {
        targets::cast_at(&mut engine, &mut next, targets::REMOVER, *target);
        for player in [PlayerId(1), PlayerId(2)] {
            commit_test_command(&mut engine, &mut next, player, MagicCommand::PassPriority);
        }
        assert!(engine.state().objects().get(*target).is_none());
    }
    commit_test_command(
        &mut engine,
        &mut next,
        PlayerId(1),
        MagicCommand::PassPriority,
    );
    (engine, next, selected)
}

fn assert_groups(removed: usize, mode: vizier_magic::ExecutionMode) {
    let (mut engine, next, selected) = ready(removed);
    let mut reference = engine.clone();
    engine.set_work_budget(8).unwrap();
    let mut evidence = work::Evidence::default();
    damage_result::answer(
        &mut engine,
        &mut reference,
        MagicCommand::PassPriority,
        PlayerId(2),
        next,
        mode,
        &mut evidence,
    );
    if removed < 3 {
        let record = engine.serialization_record();
        let evaluation = record
            .in_flight
            .as_ref()
            .unwrap()
            .evaluation
            .as_ref()
            .unwrap();
        for (register, expected) in [(3, selected[removed..2].to_vec()), (5, vec![selected[2]])] {
            assert_eq!(
                evaluation.continuation.registers.values[register],
                Some(vizier_magic::state::EvaluationValue::TargetSet(
                    expected
                        .into_iter()
                        .map(vizier_magic::state::TargetRef::Object)
                        .collect()
                ))
            );
        }
        assert!(evidence.restored_slices() > 0);
        let decision = engine.pending_object_choice_decision().unwrap();
        assert!(engine.project(PlayerId(2)).object_choice.is_none());
        let previous = evidence.restored_slices();
        damage_result::answer(
            &mut engine,
            &mut reference,
            decision.choose(selected[2]).unwrap(),
            PlayerId(1),
            next,
            mode,
            &mut evidence,
        );
        assert!(evidence.restored_slices() > previous);
        for (index, target) in selected.into_iter().enumerate() {
            let zone = if index < removed {
                ZoneKind::Graveyard
            } else if index == 2 {
                ZoneKind::Hand
            } else {
                ZoneKind::Exile
            };
            let successor = engine
                .state()
                .objects()
                .iter()
                .find_map(|(_, value)| {
                    (value.provenance.prior_object == Some(target)).then_some(value)
                })
                .expect("the selected incarnation moves exactly once");
            assert_eq!(
                engine
                    .state()
                    .root_instance()
                    .regions
                    .get(successor.location.region)
                    .unwrap()
                    .kind,
                zone
            );
        }
    } else {
        assert!(engine.pending_object_choice_decision().is_none());
    }
    assert_eq!(
        engine.state().root_instance().players[&PlayerId(1)]
            .life
            .get(),
        if removed == 3 { 20 } else { 23 }
    );
    assert!(engine.serialization_record().in_flight.is_none());
    decode_checkpoint_bytes(
        &encode_checkpoint_bytes(&engine),
        engine.card_pack().clone(),
    )
    .unwrap();
}

#[test]
fn evaluated_target_groups_filter_only_illegal_members_before_a_choice() {
    assert_groups(1, vizier_magic::ExecutionMode::Production);
}

#[test]
fn checked_target_groups_filter_only_illegal_members_before_a_choice() {
    assert_groups(1, vizier_magic::ExecutionMode::Checked);
}

#[test]
fn an_empty_legal_target_group_does_not_cancel_another_group() {
    assert_groups(2, vizier_magic::ExecutionMode::Production);
}

#[test]
fn checked_empty_legal_target_group_does_not_cancel_another_group() {
    assert_groups(2, vizier_magic::ExecutionMode::Checked);
}

#[test]
fn all_illegal_target_groups_fizzle_before_any_choice_or_effect() {
    assert_groups(3, vizier_magic::ExecutionMode::Production);
}

#[test]
fn checked_illegal_target_groups_fizzle_before_any_choice_or_effect() {
    assert_groups(3, vizier_magic::ExecutionMode::Checked);
}
