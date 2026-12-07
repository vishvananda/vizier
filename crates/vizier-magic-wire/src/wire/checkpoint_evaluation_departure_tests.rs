use super::*;
use vizier_magic::state::{EvaluationValue, ObjectReference, PlayerTopology, TopologyDescriptor};
use vizier_rules::{CaptureKind, CaptureSpec, QueryKind, RegionKind, SelectorKind};

fn departure_pack(only_departing: bool) -> CardPack {
    let original = prevention::prevention_pack(false, false);
    let mut catalog = original.catalog().clone();
    let program_id = original.abilities(original.id_for_oracle(DEVICE).unwrap())[0]
        .primary_program()
        .unwrap();
    let program = &mut catalog.programs[usize::try_from(program_id.index()).unwrap()];
    let region = Register::new(9, ValueType::Region);
    let objects = Register::new(10, ValueType::ObjectSet);
    let item = Register::new(11, ValueType::Object);
    let owner = Register::new(12, ValueType::Player);
    let filter = Register::new(13, ValueType::Int);
    let mask = Register::new(14, ValueType::Int);
    for operation in &mut program.operations {
        if let Operation::ApplyAction {
            kind: vizier_rules::ActionKind::CreateChosenSourceDamagePrevention,
            inputs,
            ..
        } = operation
        {
            inputs[0] = filter;
            inputs[1] = mask;
        }
    }
    program
        .required_capabilities
        .extend([Capability::RegionQuery, Capability::OwnerQuery]);
    program.captures = vec![CaptureSpec {
        tag: 0,
        kind: CaptureKind::SourceAtCreation,
        value_type: ValueType::ObjectSet,
    }];
    program.operations.splice(
        0..0,
        [
            Operation::ConstInt {
                out: filter,
                value: if only_departing {
                    vizier_rules::ChosenSourceFilterKind::PermanentType.runtime_tag()
                } else {
                    vizier_rules::ChosenSourceFilterKind::Any.runtime_tag()
                },
            },
            Operation::ConstInt {
                out: mask,
                value: if only_departing {
                    i64::from(vizier_content_magic::PermanentType::Creature.runtime_bit())
                } else {
                    0
                },
            },
            Operation::ResolveRegion {
                out: region,
                kind: RegionKind::Battlefield,
                owner: None,
            },
            Operation::Select {
                out: objects,
                selector: SelectorKind::ObjectsInRegion,
                inputs: vec![region],
                maximum: 3,
            },
            Operation::Capture {
                capture_tag: 0,
                value: objects,
            },
        ],
    );
    assert_eq!(program.operations.pop(), Some(Operation::Return));
    program.operations.extend([
        Operation::ForEach {
            collection: objects,
            item,
            maximum: 3,
            authority: vizier_rules::IterationAuthority::FiniteCollection,
            operations: vec![Operation::Query {
                out: owner,
                kind: QueryKind::ObjectOwner,
                inputs: vec![item],
            }],
        },
        Operation::Return,
    ]);
    let hash = catalog.canonical_hash();
    CardPack::from_compiled_catalog(catalog, original.ruleset().clone(), hash).unwrap()
}

pub(super) fn ready_with_pack(pack: CardPack) -> (MagicEngine, u64, ObjectId) {
    let fodder = pack.id_for_oracle(FODDER).unwrap();
    let device = pack.id_for_oracle(DEVICE).unwrap();
    let mut topology =
        TopologyDescriptor::standard_two_player([PlayerId(3), PlayerId(1)], 20_i64.into());
    topology.players.push(PlayerTopology {
        seat: vizier_magic::state::SeatId(2),
        player: PlayerId(2),
        starting_life: 20_i64.into(),
    });
    let mut first = vec![fodder; 8];
    first.extend([device, device]);
    let mut engine = MagicEngine::new_with_topology(
        MatchId([6; 16]),
        [31; 32],
        pack,
        &topology,
        [
            (PlayerId(1), first),
            (PlayerId(2), vec![fodder; 10]),
            (PlayerId(3), vec![fodder; 10]),
        ]
        .into(),
        2,
    )
    .unwrap();
    let mut next = 1;
    let card = engine
        .state()
        .root_instance()
        .regions
        .iter()
        .find_map(|(_, region)| {
            (region.kind == ZoneKind::Hand
                && region.scope == vizier_magic::state::RegionScope::Player(PlayerId(3)))
            .then(|| region.loose_objects[0])
        })
        .expect("third player's opening hand");
    commit_test_command(
        &mut engine,
        &mut next,
        PlayerId(3),
        MagicCommand::CastSpell { object: card },
    );
    for player in [PlayerId(3), PlayerId(1), PlayerId(2)] {
        commit_test_command(&mut engine, &mut next, player, MagicCommand::PassPriority);
    }
    let departing = object(&engine, fodder, ZoneKind::Battlefield);
    for _ in 0..64 {
        let visible = engine.project(PlayerId(1));
        if visible.turn.active_player == Some(PlayerId(1))
            && visible.turn.phase == PhaseKind::PrecombatMain
            && visible.turn.step.is_none()
        {
            break;
        }
        let (player, command) = if let Some(player) = visible.priority.holder {
            (player, MagicCommand::PassPriority)
        } else if visible.turn.step == Some(vizier_magic::state::StepKind::DeclareAttackers) {
            (
                PlayerId(3),
                MagicCommand::DeclareAttackers {
                    attacker_defenders: Vec::new(),
                    attackers: Vec::new(),
                    defender: PlayerId(1),
                    bands: Vec::new(),
                },
            )
        } else {
            assert_eq!(
                visible.turn.step,
                Some(vizier_magic::state::StepKind::DeclareBlockers)
            );
            (
                PlayerId(1),
                MagicCommand::DeclareBlockers { blocks: Vec::new() },
            )
        };
        commit_test_command(&mut engine, &mut next, player, command);
    }
    assert_eq!(
        engine.project(PlayerId(1)).turn.active_player,
        Some(PlayerId(1))
    );
    for definition in [device, device] {
        let card = object(&engine, definition, ZoneKind::Hand);
        commit_test_command(
            &mut engine,
            &mut next,
            PlayerId(1),
            MagicCommand::CastSpell { object: card },
        );
        for player in [PlayerId(1), PlayerId(2), PlayerId(3)] {
            commit_test_command(&mut engine, &mut next, player, MagicCommand::PassPriority);
        }
    }
    start_observation(&mut engine, &mut next);
    for player in [PlayerId(2), PlayerId(3)] {
        commit_test_command(&mut engine, &mut next, player, MagicCommand::PassPriority);
    }
    (engine, next, departing)
}

fn assert_information(
    state: &vizier_magic::state::MagicState,
    evaluation: &vizier_magic::state::ProgramEvaluation,
    departing: ObjectId,
) {
    let EvaluationValue::ObjectSet(values) = &evaluation.continuation.state.captures[&0] else {
        panic!("captured objects")
    };
    assert_eq!(values.len(), 3);
    assert_eq!(
        values
            .iter()
            .filter(|value| matches!(value, ObjectReference::LastKnown(_)))
            .count(),
        1
    );
    assert_eq!(
        evaluation.continuation.registers.values[10],
        Some(EvaluationValue::ObjectSet(values.clone()))
    );
    let record = state.serialization_record();
    for value in values {
        match value {
            ObjectReference::LastKnown(id) => {
                let snapshot = record.last_known.get(*id).unwrap();
                assert_eq!(snapshot.object.id, departing);
                assert_eq!(snapshot.effective_owner, PlayerId(3));
            }
            ObjectReference::Live(id) => {
                assert_ne!(*id, departing);
                assert!(state.objects().contains(*id));
            }
        }
    }
}

fn answer(
    engine: &mut MagicEngine,
    reference: &mut MagicEngine,
    owner: vizier_magic::MagicCommandMeta,
    meta: vizier_magic::MagicCommandMeta,
    command: MagicCommand,
    mode: vizier_magic::ExecutionMode,
    departing: ObjectId,
) -> usize {
    let expected = reference.submit(meta, command.clone());
    let before = engine.state().clone();
    let before_batches = engine.batches().to_vec();
    let mut outcome = engine.submit_tracked(meta, command.clone()).outcome;
    let mut slices = 0;
    while let MagicOutcome::WorkYield(_) = outcome {
        let record = engine.serialization_record();
        let work = record.boundary_work.as_ref().unwrap();
        assert_eq!(work.meta, owner);
        let retained = work.evaluation.as_ref().unwrap();
        assert!(work.completed_slices <= retained.initial_remaining_work + 1);
        assert_information(&work.working_state, &retained.evaluation, departing);
        assert_eq!(
            engine.state(),
            &before,
            "the departure transaction must remain atomic"
        );
        assert_eq!(engine.batches(), before_batches);
        let bytes = encode_checkpoint_bytes(engine);
        *engine = decode_checkpoint_bytes(&bytes, engine.card_pack().clone())
            .expect("retained departure work");
        engine.set_execution_mode(mode);
        let retry = engine.submit_tracked(meta, command.clone());
        assert!(retry.replayed);
        assert_eq!(retry.outcome, outcome);
        assert_eq!(encode_checkpoint_bytes(engine), bytes);
        outcome = engine.resume_work_tracked().unwrap().outcome;
        slices += 1;
    }
    assert_eq!(outcome, expected);
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    assert_eq!(engine.state(), reference.state());
    assert_eq!(engine.batches(), reference.batches());
    let bytes = encode_checkpoint_bytes(engine);
    let retry = engine.submit_tracked(meta, command);
    assert!(retry.replayed);
    assert_eq!(retry.outcome, outcome);
    assert_eq!(encode_checkpoint_bytes(engine), bytes);
    slices
}

fn assert_departure(mode: vizier_magic::ExecutionMode, only_departing: bool) {
    let (mut engine, next, departing) = ready_with_pack(departure_pack(only_departing));
    let mut reference = engine.clone();
    let stale = engine.pending_object_choice_decision().unwrap();
    let stale_command = stale.choose(departing).unwrap();
    let stale_meta = player_meta(&engine, PlayerId(1), next - 1);
    let pack = engine.card_pack().clone();
    let bytes = encode_checkpoint_bytes(&engine);
    engine = decode_checkpoint_bytes(&bytes, pack.clone()).unwrap();
    engine.set_execution_mode(mode);
    // Fine-grained instruction partitions have evaluator coverage. Here the
    // assertions below require restored work after departure and its answer.
    engine.set_work_budget(4).unwrap();
    let meta = player_meta(&engine, PlayerId(3), next);
    let slices = answer(
        &mut engine,
        &mut reference,
        meta,
        meta,
        MagicCommand::Concede,
        mode,
        departing,
    );
    if only_departing {
        assert!(slices > 0, "the departure resumes the retained evaluation");
    } else {
        assert_eq!(slices, 0, "the source choice still awaits an answer");
    }
    let bytes = encode_checkpoint_bytes(&engine);
    engine =
        decode_checkpoint_bytes(&bytes, pack).expect("concession retains the evaluated choice");
    engine.set_execution_mode(mode);
    assert_eq!(encode_checkpoint_bytes(&engine), bytes);
    assert!(matches!(
        engine.submit(stale_meta, stale_command),
        MagicOutcome::Rejected(_)
    ));
    assert_eq!(encode_checkpoint_bytes(&engine), bytes);
    if only_departing {
        assert!(engine.pending_object_choice_decision().is_none());
        assert!(engine.serialization_record().in_flight.is_none());
        assert_eq!(
            engine.state().root_instance().players[&PlayerId(1)]
                .life
                .get(),
            46
        );
        return;
    }
    let decision = engine.pending_object_choice_decision().unwrap();
    assert_eq!(decision.player, PlayerId(1));
    assert!(!decision.candidates.contains(&departing));
    let record = engine.serialization_record();
    let evaluation = record
        .in_flight
        .as_ref()
        .unwrap()
        .evaluation
        .as_ref()
        .unwrap();
    assert_information(engine.state(), evaluation, departing);
    assert_eq!(
        engine.state().root_instance().players[&PlayerId(1)]
            .life
            .get(),
        22
    );
    assert!(engine.project(PlayerId(2)).object_choice.is_none());
    let source = object(
        &engine,
        engine.card_pack().id_for_oracle(DEVICE).unwrap(),
        ZoneKind::Battlefield,
    );
    let command = decision.choose(source).unwrap();
    let answer_meta = player_meta(&engine, decision.player, next);
    assert!(
        answer(
            &mut engine,
            &mut reference,
            meta,
            answer_meta,
            command,
            mode,
            departing,
        ) > 0
    );
    assert_eq!(
        engine.state().root_instance().players[&PlayerId(1)]
            .life
            .get(),
        50
    );
    assert!(engine.serialization_record().in_flight.is_none());
    let bytes = encode_checkpoint_bytes(&engine);
    decode_checkpoint_bytes(&bytes, engine.card_pack().clone())
        .expect("completed departure replay");
}

#[test]
fn evaluated_source_choice_survives_another_players_departure() {
    assert_departure(vizier_magic::ExecutionMode::Production, false);
}

#[test]
fn checked_evaluated_source_choice_survives_another_players_departure() {
    assert_departure(vizier_magic::ExecutionMode::Checked, false);
}

#[test]
fn evaluated_source_choice_finishes_when_departure_removes_its_last_candidate() {
    assert_departure(vizier_magic::ExecutionMode::Production, true);
}

#[test]
fn checked_evaluated_source_choice_finishes_when_departure_removes_its_last_candidate() {
    assert_departure(vizier_magic::ExecutionMode::Checked, true);
}
