use super::*;
use vizier_rules::{ActionKind, SelectorKind};

fn pack(subject: &str) -> CardPack {
    let source = format!(
        "{CARDS}\n{}",
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000904","name":"White Guard","layout":"normal","mana_cost":"{0}","colors":["W"],"type_line":"Creature","oracle_text":"","power":"2","toughness":"2"}"#
    );
    let original = CardPack::from_json_lines(&source).unwrap();
    let mut catalog = original.catalog().clone();
    let program_id = original.abilities(original.id_for_name(subject).unwrap())[0]
        .primary_program()
        .unwrap();
    let program = &mut catalog.programs[usize::try_from(program_id.index()).unwrap()];
    let player = program.parameters[0];
    let players = Register::new(10, ValueType::PlayerSet);
    let mode = Register::new(11, ValueType::Int);
    let parameter = Register::new(12, ValueType::Int);
    let kind = ActionKind::EachPlayerResourceSequence;
    program.operations = vec![
        Operation::Select {
            out: players,
            selector: SelectorKind::PlayersInTurnOrder,
            inputs: vec![],
            maximum: 2,
        },
        Operation::ConstInt {
            out: mode,
            value: 3,
        },
        Operation::ConstInt {
            out: parameter,
            value: 0,
        },
    ];
    for (slot, amount) in [(0, 3), (1, 5)] {
        program.operations.extend(life(player, 13 + slot, amount));
        program.operations.push(Operation::ApplyAction {
            kind,
            inputs: vec![players, mode, parameter, player],
            continuation_slot: Some(slot),
            item_bound: 2,
        });
    }
    program.operations.extend(life(player, 15, 7));
    program.operations.push(Operation::Return);
    program.required_capabilities = kind
        .contract()
        .required_capabilities
        .iter()
        .copied()
        .collect();
    program
        .required_capabilities
        .insert(Capability::CoreAction(kind));
    original
        .ruleset()
        .verify(program)
        .expect("typed composed resource sequence");
    let hash = catalog.canonical_hash();
    CardPack::from_compiled_catalog(catalog, original.ruleset().clone(), hash).unwrap()
}

fn life(player: Register, index: u16, value: i64) -> [Operation; 2] {
    let amount = Register::new(index, ValueType::Int);
    [
        Operation::ConstInt { out: amount, value },
        Operation::ProposeEvent {
            kind: ProposalKind::LifeChange,
            inputs: vec![player, amount],
        },
    ]
}

fn committed(engine: &mut MagicEngine, player: PlayerId, id: u64, command: MagicCommand) {
    let outcome = engine.submit(meta(engine, player, id), command);
    assert!(
        matches!(outcome, MagicOutcome::Committed(_)),
        "setup: {outcome:?}"
    );
}

fn ready(subject: &str) -> (MagicEngine, u64) {
    let pack = pack(subject);
    let mut deck = vec![pack.id_for_name("Library Filler").unwrap(); 20];
    deck.extend([
        pack.id_for_name(subject).unwrap(),
        pack.id_for_name("White Guard").unwrap(),
    ]);
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"compose-resource"),
        [29; 32],
        pack,
        [(A, deck.clone()), (B, deck)],
        2,
    )
    .unwrap();
    let guard = object(&engine, "White Guard", ZoneKind::Hand);
    committed(&mut engine, A, 1, MagicCommand::CastSpell { object: guard });
    committed(&mut engine, A, 2, MagicCommand::PassPriority);
    committed(&mut engine, B, 3, MagicCommand::PassPriority);
    let card = object(&engine, subject, ZoneKind::Hand);
    committed(&mut engine, A, 4, MagicCommand::CastSpell { object: card });
    committed(&mut engine, A, 5, MagicCommand::PassPriority);
    if subject == "Library Device" {
        committed(&mut engine, B, 6, MagicCommand::PassPriority);
        let source = object(&engine, subject, ZoneKind::Battlefield);
        committed(
            &mut engine,
            A,
            7,
            MagicCommand::ActivateAbility {
                activation: AbilityActivation {
                    source,
                    ability_ordinal: 0,
                },
            },
        );
        committed(&mut engine, A, 8, MagicCommand::PassPriority);
        (engine, 9)
    } else {
        (engine, 6)
    }
}

fn run(subject: &str, budget: u32, mode: ExecutionMode) -> MagicEngine {
    let (mut engine, id) = ready(subject);
    engine.set_work_budget(budget).unwrap();
    engine.set_execution_mode(mode);
    let guard = object(&engine, "White Guard", ZoneKind::Battlefield);
    let resolution_meta = meta(&engine, B, id);
    let mut outcome = submit_restoring(
        &mut engine,
        resolution_meta,
        MagicCommand::PassPriority,
        mode,
    );
    for (expected_life, tap) in [(23, false), (28, true)] {
        let decision = engine
            .project(A)
            .object_group
            .unwrap_or_else(|| panic!("resource choice: {outcome:?}"));
        assert_eq!(decision.subject, A);
        assert_eq!(decision.authority, A);
        assert_eq!(decision.candidates.len(), 1);
        let record = engine.serialization_record();
        assert!(matches!(record.in_flight.unwrap().stage,
            vizier_magic_wire::InFlightStage::ObjectGroupChoice { candidates, .. }
                if candidates == [guard]));
        assert!(engine.project(B).object_group.is_none());
        assert_eq!(decision.minimum, 0);
        assert_eq!(
            engine.state().root_instance().players[&A].life.get(),
            expected_life
        );
        let checkpoint = encode_checkpoint_bytes(&engine);
        engine = decode_checkpoint_bytes(&checkpoint, engine.card_pack().clone()).unwrap();
        engine.set_execution_mode(mode);
        assert_eq!(encode_checkpoint_bytes(&engine), checkpoint);
        assert_corrupt_request_rejected(&engine);
        for objects in [
            vec![guard, guard],
            vec![object(&engine, "Library Filler", ZoneKind::Library)],
        ] {
            let invalid = MagicCommand::ChooseObjectGroup {
                decision_id: decision.id,
                decision_revision: decision.revision,
                objects,
            };
            assert!(matches!(
                engine.submit(meta(&engine, A, id), invalid),
                MagicOutcome::Rejected(_)
            ));
            assert_eq!(encode_checkpoint_bytes(&engine), checkpoint);
        }
        let answer = MagicCommand::ChooseObjectGroup {
            decision_id: decision.id,
            decision_revision: decision.revision,
            objects: if tap { vec![guard] } else { vec![] },
        };
        assert!(matches!(
            engine.submit(meta(&engine, B, id), answer.clone()),
            MagicOutcome::Rejected(_)
        ));
        assert_eq!(encode_checkpoint_bytes(&engine), checkpoint);
        let answer_meta = meta(&engine, A, id);
        outcome = submit_restoring(&mut engine, answer_meta, answer.clone(), mode);
        let finished = encode_checkpoint_bytes(&engine);
        let retry = engine.submit_tracked(answer_meta, answer);
        assert!(retry.replayed);
        assert_eq!(retry.outcome, outcome);
        assert_eq!(encode_checkpoint_bytes(&engine), finished);
    }
    assert!(
        matches!(outcome, MagicOutcome::Committed(_)),
        "finished: {outcome:?}"
    );
    assert_eq!(engine.state().root_instance().players[&A].life.get(), 35);
    assert!(matches!(
        &engine.state().objects().get(guard).unwrap().role,
        vizier_magic_wire::state::ObjectRole::Permanent(permanent) if permanent.tapped
    ));
    assert!(engine.pending_work_meta().is_none());
    engine
}

fn assert_corrupt_request_rejected(engine: &MagicEngine) {
    for duplicate in [false, true] {
        let mut record = engine.serialization_record();
        let cursor = record.in_flight.as_mut().unwrap();
        let request = cursor
            .evaluation
            .as_mut()
            .unwrap()
            .requests
            .front_mut()
            .unwrap();
        let vizier_magic_wire::state::EvaluationRequest::CoordinatedLandSelection(request) =
            request
        else {
            panic!("coordinated resource request");
        };
        if duplicate {
            request.players.push(A);
        } else {
            request.controller = PlayerId(u32::MAX);
        }
        cursor.refresh_hash();
        assert!(
            MagicEngine::from_serialization_record(engine.card_pack().clone(), record).is_err()
        );
    }
}

#[test]
fn coordinated_resource_sequences_compose_in_spells_and_activated_abilities() {
    for subject in ["Library Spell", "Library Device"] {
        let reference = run(subject, 64, ExecutionMode::Production);
        for (budget, mode) in [(1, ExecutionMode::Production), (1, ExecutionMode::Checked)] {
            let checked = run(subject, budget, mode);
            assert_eq!(checked.state(), reference.state());
            assert_eq!(checked.batches(), reference.batches());
        }
    }
}

#[test]
fn coordinated_resource_concession_clears_the_typed_request() {
    for subject in ["Library Spell", "Library Device"] {
        let (mut engine, id) = ready(subject);
        engine.submit(meta(&engine, B, id), MagicCommand::PassPriority);
        assert!(engine.project(A).object_group.is_some());
        let pack = engine.card_pack().clone();
        engine = decode_checkpoint_bytes(&encode_checkpoint_bytes(&engine), pack.clone()).unwrap();
        assert!(matches!(
            engine.submit(meta(&engine, A, 100), MagicCommand::Concede),
            MagicOutcome::Committed(_)
        ));
        assert!(engine.project(A).object_group.is_none());
        decode_checkpoint_bytes(&encode_checkpoint_bytes(&engine), pack)
            .expect("resource concession replay");
    }
}
