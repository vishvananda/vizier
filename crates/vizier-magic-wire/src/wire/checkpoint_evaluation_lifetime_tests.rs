use super::*;
use vizier_magic::state::{EvaluationValue, ObjectReference};
use vizier_rules::{
    ActionKind, CaptureKind, CaptureSpec, IterationAuthority, QueryKind, RegionKind, SelectorKind,
};

const SPELL: &str = "00000000-0000-4000-8000-000000001104";

fn lifetime_pack(spell: bool) -> CardPack {
    let sources = format!(
        "{}{}",
        include_str!("../../../../fixtures/cards/draw-observation-continuation.jsonl"),
        include_str!("../../../../fixtures/cards/prevention-spell-continuation.jsonl")
    );
    let original = CardPack::from_json_lines(&sources).unwrap();
    let pack = composed_pack(&original, 3, |program| {
        let player = Register::new(0, ValueType::Player);
        let parameter = Register::new(1, ValueType::Object);
        let source = Register::new(2, ValueType::Object);
        let objects = Register::new(3, ValueType::ObjectSet);
        let stack = Register::new(4, ValueType::Region);
        let exile = Register::new(5, ValueType::Region);
        let hand = Register::new(6, ValueType::Region);
        let target = Register::new(7, ValueType::Target);
        let zero = Register::new(8, ValueType::Int);
        let gain = Register::new(9, ValueType::Bool);
        let owner = Register::new(10, ValueType::Player);
        let amount = Register::new(11, ValueType::Int);
        let life = Register::new(12, ValueType::Int);
        let initial_amount = Register::new(13, ValueType::Int);
        let stale_target = Register::new(14, ValueType::Target);
        let recipient = Register::new(15, ValueType::Target);
        program.parameters = vec![player];
        program.captures = vec![CaptureSpec {
            tag: 0,
            kind: CaptureKind::SourceAtCreation,
            value_type: ValueType::Object,
        }];
        program.required_capabilities = [
            Capability::CandidateSelection,
            Capability::RegionQuery,
            Capability::ZoneMoveProposal,
            Capability::CoreAction(ActionKind::CreateChosenSourceDamagePrevention),
            Capability::PlayerDecision,
            Capability::OwnerQuery,
            Capability::LifeChangeProposal,
            Capability::StateQuery,
            Capability::DamageProposal,
        ]
        .into();
        program.operations = if spell {
            vec![
                Operation::ResolveRegion {
                    out: stack,
                    kind: RegionKind::Stack,
                    owner: None,
                },
                Operation::Select {
                    out: objects,
                    selector: SelectorKind::ObjectsInRegion,
                    inputs: vec![stack],
                    maximum: 1,
                },
            ]
        } else {
            program.parameters.push(parameter);
            vec![Operation::AsObjectSet {
                out: objects,
                input: parameter,
            }]
        };
        program.operations.extend([
            Operation::ConstInt {
                out: initial_amount,
                value: 2,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::LifeChange,
                inputs: vec![player, initial_amount],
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
            Operation::ConstInt {
                out: zero,
                value: 0,
            },
            Operation::ConstBool {
                out: gain,
                value: false,
            },
            Operation::ForEach {
                collection: objects,
                item: source,
                maximum: 1,
                authority: IterationAuthority::FiniteCollection,
                operations: vec![
                    Operation::Capture {
                        capture_tag: 0,
                        value: source,
                    },
                    Operation::AsTarget {
                        out: target,
                        input: source,
                    },
                    Operation::ProposeEvent {
                        kind: ProposalKind::ZoneMove,
                        inputs: vec![target, exile, player],
                    },
                    Operation::AsTarget {
                        out: recipient,
                        input: player,
                    },
                    Operation::ProposeEvent {
                        kind: ProposalKind::Damage,
                        inputs: vec![recipient, initial_amount],
                    },
                    Operation::ApplyAction {
                        kind: ActionKind::CreateChosenSourceDamagePrevention,
                        inputs: vec![zero, zero, gain],
                        continuation_slot: Some(0),
                        item_bound: 4,
                    },
                    Operation::Query {
                        out: owner,
                        kind: QueryKind::ObjectOwner,
                        inputs: vec![source],
                    },
                    Operation::ConstInt {
                        out: amount,
                        value: 3,
                    },
                    Operation::ProposeEvent {
                        kind: ProposalKind::LifeChange,
                        inputs: vec![owner, amount],
                    },
                    // A retained information reference must not turn the old
                    // incarnation into a legal mutation target after its move.
                    Operation::AsTarget {
                        out: stale_target,
                        input: source,
                    },
                    Operation::ProposeEvent {
                        kind: ProposalKind::ZoneMove,
                        inputs: vec![stale_target, hand, player],
                    },
                ],
            },
            Operation::Query {
                out: life,
                kind: QueryKind::PlayerLifeTotal,
                inputs: vec![player],
            },
            Operation::ProposeEvent {
                kind: ProposalKind::LifeChange,
                inputs: vec![player, life],
            },
            Operation::Return,
        ]);
    });
    if !spell {
        return pack;
    }
    let mut catalog = pack.catalog().clone();
    let from = pack.abilities(pack.id_for_oracle(DEVICE).unwrap())[0]
        .primary_program()
        .unwrap();
    let to = pack
        .spell_ability_definition(pack.id_for_oracle(SPELL).unwrap())
        .unwrap()
        .primary_program()
        .unwrap();
    catalog.programs[usize::try_from(to.index()).unwrap()] =
        catalog.programs[usize::try_from(from.index()).unwrap()].clone();
    let hash = catalog.canonical_hash();
    CardPack::from_compiled_catalog(catalog, pack.ruleset().clone(), hash).unwrap()
}

fn ready(pack: &CardPack, spell: bool) -> (MagicEngine, u64) {
    if !spell {
        return ready_with_pack(pack, 1);
    }
    let library = pack.id_for_oracle(LIBRARY).unwrap();
    let card = pack.id_for_oracle(SPELL).unwrap();
    let fodder = pack.id_for_oracle(FODDER).unwrap();
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId([6; 16]),
        [31; 32],
        pack.clone(),
        [
            (PlayerId(1), vec![fodder, card, library]),
            (PlayerId(2), vec![fodder; 3]),
        ],
        2,
    )
    .unwrap();
    let mut next = 1;
    let source = object(&engine, library, ZoneKind::Hand);
    commit_test_command(
        &mut engine,
        &mut next,
        PlayerId(1),
        MagicCommand::CastSpell { object: source },
    );
    for player in [PlayerId(1), PlayerId(2)] {
        commit_test_command(&mut engine, &mut next, player, MagicCommand::PassPriority);
    }
    let source = object(&engine, card, ZoneKind::Hand);
    commit_test_command(
        &mut engine,
        &mut next,
        PlayerId(1),
        MagicCommand::CastSpell { object: source },
    );
    commit_test_command(
        &mut engine,
        &mut next,
        PlayerId(1),
        MagicCommand::PassPriority,
    );
    (engine, next)
}

fn assert_lifetime(spell: bool, mode: vizier_magic::ExecutionMode, budget: u32) {
    let pack = lifetime_pack(spell);
    let (mut engine, next) = ready(&pack, spell);
    let definition = pack
        .id_for_oracle(if spell { SPELL } else { DEVICE })
        .unwrap();
    let old = object(
        &engine,
        definition,
        if spell {
            ZoneKind::Stack
        } else {
            ZoneKind::Battlefield
        },
    );
    let mut reference = engine.clone();
    engine.set_execution_mode(mode);
    engine.set_work_budget(budget).unwrap();
    prevention::answer(
        &mut engine,
        &mut reference,
        next,
        MagicCommand::PassPriority,
        mode,
    );
    let successor = object(&engine, definition, ZoneKind::Exile);
    assert_ne!(old, successor);
    assert_eq!(
        engine.state().root_instance().players[&PlayerId(1)]
            .life
            .get(),
        20
    );
    let record = engine.serialization_record();
    let evaluation = record
        .in_flight
        .as_ref()
        .unwrap()
        .evaluation
        .as_ref()
        .unwrap();
    let known = match evaluation.continuation.registers.values[2]
        .as_ref()
        .unwrap()
    {
        EvaluationValue::Object(reference @ ObjectReference::LastKnown(_)) => reference.clone(),
        other => panic!("the old incarnation needs retained information: {other:?}"),
    };
    assert_eq!(
        evaluation.continuation.state.captures[&0],
        EvaluationValue::Object(known.clone())
    );
    assert_eq!(
        evaluation.continuation.registers.values[3],
        Some(EvaluationValue::ObjectSet(vec![known.clone()]))
    );
    assert_eq!(
        evaluation.continuation.cursor.frames[0]
            .iteration
            .as_ref()
            .unwrap()
            .values,
        vec![EvaluationValue::Object(known)]
    );
    let bytes = encode_checkpoint_bytes(&engine);
    engine = decode_checkpoint_bytes(&bytes, pack.clone()).expect("departed-source decision");
    engine.set_execution_mode(mode);
    assert_eq!(encode_checkpoint_bytes(&engine), bytes);
    let decision = engine
        .pending_object_choice_decision()
        .expect("source selection after the move");
    assert!(engine.project(PlayerId(2)).object_choice.is_none());
    let library = object(
        &engine,
        pack.id_for_oracle(LIBRARY).unwrap(),
        ZoneKind::Battlefield,
    );
    let command = decision.choose(library).unwrap();
    prevention::answer(&mut engine, &mut reference, next, command, mode);
    assert_eq!(
        engine.state().root_instance().players[&PlayerId(1)]
            .life
            .get(),
        46
    );
    assert_eq!(object(&engine, definition, ZoneKind::Exile), successor);
    assert!(engine.serialization_record().in_flight.is_none());
    decode_checkpoint_bytes(&encode_checkpoint_bytes(&engine), pack)
        .expect("completed lifetime replay");
}

#[test]
fn evaluated_ability_preserves_departed_source_information() {
    assert_lifetime(false, vizier_magic::ExecutionMode::Production, 1_000);
}

#[test]
fn checked_evaluated_ability_restores_departed_source_across_work_slices() {
    assert_lifetime(false, vizier_magic::ExecutionMode::Checked, 2);
}

#[test]
fn evaluated_spell_continues_after_leaving_the_stack() {
    assert_lifetime(true, vizier_magic::ExecutionMode::Production, 1_000);
}

#[test]
fn checked_evaluated_spell_restores_after_leaving_the_stack() {
    assert_lifetime(true, vizier_magic::ExecutionMode::Checked, 2);
}

#[test]
fn evaluated_work_rejects_stale_information_with_a_recomputed_hash() {
    let pack = lifetime_pack(true);
    let (mut engine, next) = ready(&pack, true);
    let old = object(&engine, pack.id_for_oracle(SPELL).unwrap(), ZoneKind::Stack);
    engine.set_work_budget(2).unwrap();
    let mut outcome = engine
        .submit_tracked(
            player_meta(&engine, PlayerId(2), next),
            MagicCommand::PassPriority,
        )
        .outcome;
    loop {
        assert!(matches!(outcome, MagicOutcome::WorkYield(_)), "{outcome:?}");
        let record = engine.serialization_record();
        let work = record.boundary_work.as_ref().unwrap();
        let evaluation = &work.evaluation.as_ref().unwrap().evaluation;
        if matches!(
            evaluation.continuation.registers.values.get(2),
            Some(Some(EvaluationValue::Object(ObjectReference::LastKnown(_))))
        ) {
            break;
        }
        assert!(
            work.completed_slices <= work.evaluation.as_ref().unwrap().initial_remaining_work + 1
        );
        outcome = engine.resume_work_tracked().unwrap().outcome;
    }
    let valid = encode_checkpoint_bytes(&engine);
    decode_checkpoint_bytes(&valid, pack.clone()).expect("valid retired resolving work");
    // A register can keep the reference of the object that the resolution
    // moved: its last known information answers (rule 608.2h). An object
    // that never existed has none.
    for (reference, answers) in [
        (ObjectReference::Live(old), true),
        (
            ObjectReference::Live(vizier_core::ObjectId::from_parts(
                old.slot,
                old.generation + 10,
            )),
            false,
        ),
        (
            ObjectReference::LastKnown(vizier_magic::state::LastKnownId::from_index(u32::MAX)),
            false,
        ),
    ] {
        let stale = format!("{reference:?}");
        let mut record = engine.serialization_record();
        let retained = record
            .boundary_work
            .as_mut()
            .unwrap()
            .evaluation
            .as_mut()
            .unwrap();
        let continuation = &mut retained.evaluation.continuation;
        // Keep the loop item and collection coherent so identity admission,
        // rather than a checksum or instruction-position mismatch, rejects it.
        continuation.registers.values[2] = Some(EvaluationValue::Object(reference.clone()));
        continuation.registers.values[3] =
            Some(EvaluationValue::ObjectSet(vec![reference.clone()]));
        continuation
            .state
            .captures
            .insert(0, EvaluationValue::Object(reference.clone()));
        continuation.cursor.frames[0]
            .iteration
            .as_mut()
            .unwrap()
            .values = vec![EvaluationValue::Object(reference)];
        let program =
            &pack.catalog().programs[usize::try_from(retained.evaluation.program.index()).unwrap()];
        continuation
            .validate_for_program(program, pack.ruleset().verify(program).unwrap())
            .expect("corrupt identity still satisfies the typed program position");
        retained.resume_hash = retained.calculate_hash();
        assert_eq!(
            MagicEngine::from_serialization_record(pack.clone(), record).is_ok(),
            answers,
            "{stale}"
        );
    }
}
