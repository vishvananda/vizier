use super::*;
use vizier_rules::{Capability, Operation, Program, ProposalKind, QueryKind, Register, ValueType};

fn composed_pack(computed_mask: bool) -> CardPack {
    composed_pack_with(computed_mask, |_| {})
}

fn composed_pack_with(computed_mask: bool, edit: impl FnOnce(&mut Program)) -> CardPack {
    let original = CardPack::from_json_lines(&cards()).expect("source pack");
    composed_pack_from(&original, computed_mask, edit)
}

fn composed_pack_from(
    original: &CardPack,
    computed_mask: bool,
    edit: impl FnOnce(&mut Program),
) -> CardPack {
    let mut catalog = original.catalog().clone();
    let definition = original.id_for_oracle(SINDBAD).expect("draw source");
    let ability = original
        .abilities(definition)
        .into_iter()
        .next()
        .expect("activation");
    let program_id = ability.primary_program().expect("activation program");
    let program = &mut catalog.programs[usize::try_from(program_id.index()).unwrap()];
    let player = program.parameters[0];
    let Operation::ConstInt { out: mask, value } = program.operations[0] else {
        panic!("source mask constant")
    };
    if computed_mask {
        let part = Register::new(2, ValueType::Int);
        let zero = Register::new(3, ValueType::Int);
        program.operations.splice(
            0..1,
            [
                Operation::ConstInt { out: part, value },
                Operation::ConstInt {
                    out: zero,
                    value: 0,
                },
                Operation::CheckedAdd {
                    out: mask,
                    left: part,
                    right: zero,
                },
            ],
        );
    }
    let amount = Register::new(4, ValueType::Int);
    assert_eq!(program.operations.pop(), Some(Operation::Return));
    program.operations.extend([
        Operation::ConstInt {
            out: amount,
            value: 3,
        },
        Operation::ProposeEvent {
            kind: ProposalKind::LifeChange,
            inputs: vec![player, amount],
        },
        Operation::Return,
    ]);
    program
        .required_capabilities
        .insert(Capability::LifeChangeProposal);
    edit(program);
    original
        .ruleset()
        .verify(program)
        .expect("composed program verifies");
    // This is a synthetic IR contract test, not a publishable Oracle definition.
    // Admit the complete typed catalog before constructing any game state.
    let hash = catalog.canonical_hash();
    CardPack::from_compiled_catalog(catalog, original.ruleset().clone(), hash)
        .expect("admit composed program")
}

#[path = "draw_observation_skip_tests.rs"]
mod skip;

fn assert_draw_composition(computed_mask: bool) {
    let checked = resolve_composition(computed_mask, crate::ExecutionMode::Checked);
    let production = resolve_composition(computed_mask, crate::ExecutionMode::Production);
    assert_eq!(checked.state, production.state);
    assert_eq!(checked.batches(), production.batches());
}

fn pending_composition(computed_mask: bool, mode: crate::ExecutionMode) -> (MagicEngine, Driver) {
    let (mut engine, _, mut driver, first, _) = setup_battlefield_with_pack(
        MatchId(*b"draw-compose-001"),
        composed_pack(computed_mask),
        &[SINDBAD, LIBRARY_OF_LENG, BEARS],
        &[],
    );
    move_to_zone(
        &mut engine,
        first[2],
        ZoneKind::Library,
        Some(PlayerId(1)),
        ObjectRole::ZoneCard,
        971,
    );
    engine.batches.clear();
    engine.idempotency.clear();
    engine.initial_state = crate::game::share_state(engine.state.clone());
    engine.set_execution_mode(mode);
    let outcome = resolve_sindbad(&mut engine, &mut driver, first[0]);
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    (engine, driver)
}

fn resolve_composition(computed_mask: bool, mode: crate::ExecutionMode) -> MagicEngine {
    let (mut engine, driver) = pending_composition(computed_mask, mode);
    let decision = engine
        .pending_discard_placement_decision()
        .expect("evaluated draw still offers the discard replacement");
    assert_eq!(decision.cards.len(), 1);
    assert_eq!(
        engine.player(PlayerId(1)).unwrap().life,
        CheckedI64::new(20),
        "following work waits for the replacement choice"
    );
    let drawn = decision.cards[0];
    let mut restored =
        MagicEngine::from_serialization_record(engine.pack.clone(), engine.serialization_record())
            .expect("restore evaluated discard decision");
    restored.set_execution_mode(mode);
    let command = decision
        .choose(vec![drawn])
        .expect("put exact drawn card on top");
    let meta = driver.meta(&engine, PlayerId(1));
    let outcome = engine.submit(meta, command.clone());
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    assert_eq!(restored.submit(meta, command.clone()), outcome);
    assert_eq!(
        engine.serialization_record(),
        restored.serialization_record()
    );
    let record = engine.serialization_record();
    assert_eq!(engine.submit(meta, command), outcome, "exact resume retry");
    assert_eq!(engine.serialization_record(), record);
    assert_eq!(
        engine.player(PlayerId(1)).unwrap().life,
        CheckedI64::new(23),
        "resume executes the following life-change proposal"
    );
    assert!(
        engine
            .objects_in(engine.location(ZoneKind::Library, Some(PlayerId(1))))
            .last()
            .is_some_and(
                |object| engine.card_definition(*object) == engine.pack.id_for_oracle(BEARS)
            )
    );
    assert_eq!(
        MagicEngine::production_replay(engine.initial_state().clone(), engine.batches())
            .expect("composed draw replay"),
        engine.state
    );
    engine
}

#[test]
fn discard_replacement_resumes_the_following_program_action() {
    assert_draw_composition(false);
}

#[test]
fn discard_replacement_uses_the_computed_draw_operand() {
    assert_draw_composition(true);
}

#[test]
fn evaluated_decisions_validate_program_position_and_stage_beyond_the_hash() {
    let (engine, _) = pending_composition(true, crate::ExecutionMode::Checked);
    for field in 0..7 {
        let mut record = engine.serialization_record();
        let cursor = record.in_flight.as_mut().unwrap();
        let evaluation = cursor.evaluation.as_mut().unwrap();
        match field {
            0 => evaluation.program = vizier_content_magic::ProgramId::from_index(u32::MAX),
            1 => evaluation.continuation.state.remaining_work = u64::MAX,
            2 => evaluation.continuation.cursor.root_next = u32::MAX,
            3 => evaluation.continuation.failed = true,
            4 => evaluation.continuation.cursor.complete = true,
            5 => {
                cursor.stage = crate::game::in_flight::InFlightStage::Payment(
                    crate::state::StackChoices::default(),
                );
            }
            6 => {
                cursor.evaluation = None;
            }
            _ => unreachable!(),
        }
        cursor.refresh_hash();
        assert_eq!(
            crate::game::resolution_evaluation::validate(&engine, cursor),
            Err(crate::EngineFault::InvalidInFlightCursor),
            "the live evaluator rejects corrupt field {field} independently of the cursor hash"
        );
        assert!(
            MagicEngine::from_serialization_record(engine.pack.clone(), record).is_err(),
            "corrupt evaluated decision field {field}"
        );
    }
}

#[test]
fn following_queries_observe_each_prior_reduced_effect() {
    for nonland in [false, true] {
        let pack = composed_pack_with(true, |program| {
            assert_eq!(program.operations.pop(), Some(Operation::Return));
            let life = Register::new(5, ValueType::Int);
            program.operations.extend([
                Operation::Query {
                    out: life,
                    kind: QueryKind::PlayerLifeTotal,
                    inputs: vec![program.parameters[0]],
                },
                Operation::ProposeEvent {
                    kind: ProposalKind::LifeChange,
                    inputs: vec![program.parameters[0], life],
                },
                Operation::Return,
            ]);
            program.required_capabilities.insert(Capability::StateQuery);
        });
        let (mut engine, _, mut driver, first, _) = setup_battlefield_with_pack(
            MatchId(*b"draw-followquery"),
            pack,
            &[SINDBAD, BEARS],
            &[],
        );
        if nonland {
            move_to_zone(
                &mut engine,
                first[1],
                ZoneKind::Library,
                Some(PlayerId(1)),
                ObjectRole::ZoneCard,
                972,
            );
        }
        engine.batches.clear();
        engine.idempotency.clear();
        engine.initial_state = crate::game::share_state(engine.state.clone());
        let outcome = resolve_sindbad(&mut engine, &mut driver, first[0]);
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
        assert_eq!(
            engine.player(PlayerId(1)).unwrap().life,
            CheckedI64::new(46)
        );
        assert_eq!(
            MagicEngine::production_replay(engine.initial_state().clone(), engine.batches())
                .expect("ordered reducer replay"),
            engine.state
        );
    }
}

#[test]
fn looped_draws_preserve_each_evaluated_recipient_and_reveal_only_the_drawn_card() {
    let pack = composed_pack_with(true, |program| {
        let players = Register::new(6, ValueType::PlayerSet);
        let player = Register::new(5, ValueType::Player);
        assert_eq!(program.operations.pop(), Some(Operation::Return));
        let mut body = std::mem::take(&mut program.operations);
        for operation in &mut body {
            match operation {
                Operation::ApplyAction { inputs, .. } | Operation::ProposeEvent { inputs, .. } => {
                    assert_eq!(inputs[0], program.parameters[0]);
                    inputs[0] = player;
                }
                _ => {}
            }
        }
        program.operations = vec![
            Operation::Select {
                out: players,
                selector: vizier_rules::SelectorKind::PlayersInTurnOrder,
                inputs: Vec::new(),
                maximum: 2,
            },
            Operation::ForEach {
                collection: players,
                item: player,
                maximum: 2,
                authority: vizier_rules::IterationAuthority::FiniteCollection,
                operations: body,
            },
            Operation::Return,
        ];
        program
            .required_capabilities
            .insert(Capability::CandidateSelection);
    });
    let (mut engine, _, mut driver, first, second) = setup_battlefield_with_pack(
        MatchId(*b"draw-loop-player"),
        pack,
        &[SINDBAD, LIBRARY_OF_LENG, BEARS, BEARS],
        &[LIBRARY_OF_LENG, BEARS],
    );
    for (index, (object, player, zone)) in [
        (first[2], PlayerId(1), ZoneKind::Library),
        (second[1], PlayerId(2), ZoneKind::Library),
        (first[3], PlayerId(1), ZoneKind::Hand),
    ]
    .into_iter()
    .enumerate()
    {
        move_to_zone(
            &mut engine,
            object,
            zone,
            Some(player),
            ObjectRole::ZoneCard,
            980 + u64::try_from(index).unwrap(),
        );
    }
    engine.batches.clear();
    engine.idempotency.clear();
    engine.initial_state = crate::game::share_state(engine.state.clone());
    let outcome = resolve_sindbad(&mut engine, &mut driver, first[0]);
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    for player in [PlayerId(1), PlayerId(2)] {
        let owner = engine.in_flight.as_ref().unwrap().meta;
        assert_eq!(
            owner.actor,
            ActorId(102),
            "the original resolving command owns both choices"
        );
        let decision = engine
            .pending_discard_placement_decision()
            .expect("loop draw choice");
        assert_eq!(decision.player, player);
        assert_eq!(decision.cards.len(), 1);
        let drawn = decision.cards[0];
        assert_eq!(engine.owner(drawn), Some(player));
        assert_eq!(engine.player(player).unwrap().life, CheckedI64::new(20));
        let events = &engine.batches().last().unwrap().events;
        for viewer in [PlayerId(1), PlayerId(2)] {
            let revealed = events
                .iter()
                .filter_map(|event| match &event.kind {
                    MagicEventKind::ObjectKnowledgeGranted {
                        viewer: recipient,
                        grants,
                        ..
                    } if *recipient == viewer => Some(grants),
                    _ => None,
                })
                .flatten()
                .map(|grant| grant.object)
                .collect::<Vec<_>>();
            assert_eq!(
                revealed,
                [drawn],
                "only this draw is revealed to {viewer:?}"
            );
        }
        engine = MagicEngine::from_serialization_record(
            engine.pack.clone(),
            engine.serialization_record(),
        )
        .expect("restore loop iteration");
        let outcome = engine.submit(
            driver.meta(&engine, player),
            decision.choose(vec![drawn]).unwrap(),
        );
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
        assert_eq!(engine.player(player).unwrap().life, CheckedI64::new(23));
    }
    assert!(engine.pending_discard_placement_decision().is_none());
    assert_eq!(
        MagicEngine::production_replay(engine.initial_state().clone(), engine.batches())
            .expect("looped resolution replay"),
        engine.state
    );
}
