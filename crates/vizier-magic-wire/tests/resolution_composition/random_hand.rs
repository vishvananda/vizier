use super::*;
use vizier_rules::ActionKind;

fn mixed_pack(subject: &str) -> CardPack {
    let cards = CARDS.replace(
        "\"mana_cost\":\"{0}\",\"type_line\":\"Creature\"",
        "\"mana_cost\":\"{2}\",\"type_line\":\"Creature\"",
    );
    let original = CardPack::from_json_lines(&cards).unwrap();
    let mut catalog = original.catalog().clone();
    let definition = original.id_for_name(subject).unwrap();
    let program_id = original.abilities(definition)[0].primary_program().unwrap();
    let program = &mut catalog.programs[usize::try_from(program_id.index()).unwrap()];
    let player = program.parameters[0];
    let mode = Register::new(10, ValueType::Int);
    let unit = Register::new(11, ValueType::Int);
    let discard = |slot| Operation::ApplyAction {
        kind: ActionKind::DiscardChosen,
        inputs: vec![player, player],
        continuation_slot: Some(slot),
        item_bound: 8,
    };
    program.operations = vec![
        discard(0),
        Operation::ConstInt {
            out: unit,
            value: 1,
        },
        Operation::CheckedAdd {
            out: mode,
            left: unit,
            right: unit,
        },
        Operation::ApplyAction {
            kind: ActionKind::RandomHandProcedure,
            inputs: vec![player, mode],
            continuation_slot: Some(1),
            item_bound: 8,
        },
        discard(2),
        Operation::Return,
    ];
    program.required_capabilities = [
        Capability::CandidateSelection,
        Capability::PlayerDecision,
        Capability::CoreAction(ActionKind::DiscardChosen),
        Capability::CoreAction(ActionKind::RandomHandProcedure),
        Capability::DiscardProposal,
        Capability::LifeChangeProposal,
        Capability::RevealProposal,
    ]
    .into();
    original
        .ruleset()
        .verify(program)
        .expect("mixed typed program");
    let hash = catalog.canonical_hash();
    CardPack::from_compiled_catalog(catalog, original.ruleset().clone(), hash).unwrap()
}

fn sequence(subject: &str, budget: u32, mode: ExecutionMode, pay: bool) -> MagicEngine {
    let (mut engine, pack, id) = ready_with_pack(subject, mixed_pack(subject), 4);
    engine.set_execution_mode(mode);
    engine.set_work_budget(budget).unwrap();
    let resolution = meta(&engine, B, id);
    let mut outcome = submit_restoring(&mut engine, resolution, MagicCommand::PassPriority, mode);
    for (step, count) in [3, 1, if pay { 2 } else { 1 }].into_iter().enumerate() {
        let choice = engine.project(A).object_choice.expect("retained choice");
        let record = engine.serialization_record();
        let cursor = record.in_flight.unwrap();
        let vizier_magic_wire::InFlightStage::ObjectChoice { candidates, .. } = cursor.stage else {
            panic!("object choice at step {step}: {outcome:?}");
        };
        assert_eq!(candidates.len(), count, "choice kind at step {step}");
        let selected = candidates[0];
        let location = engine.state().objects().get(selected).unwrap().location;
        let zone = engine
            .state()
            .root_instance()
            .regions
            .get(location.region)
            .unwrap()
            .kind;
        assert_eq!(
            zone,
            if step == 1 {
                ZoneKind::Stack
            } else {
                ZoneKind::Hand
            }
        );
        let checkpoint = encode_checkpoint_bytes(&engine);
        engine =
            decode_checkpoint_bytes(&checkpoint, pack.clone()).expect("mixed choice checkpoint");
        engine.set_execution_mode(mode);
        assert_eq!(encode_checkpoint_bytes(&engine), checkpoint);
        if step == 1 {
            assert_corrupt_request_rejected(&engine);
        }
        assert!(engine.project(B).object_choice.is_none());
        let answer = if step == 1 && !pay {
            MagicCommand::DecisionCancellation {
                decision_id: choice.id,
                decision_revision: choice.revision,
            }
        } else {
            MagicCommand::ChooseObject {
                decision_id: choice.id,
                decision_revision: choice.revision,
                object: selected,
            }
        };
        assert!(matches!(
            engine.submit(meta(&engine, B, id), answer.clone()),
            MagicOutcome::Rejected(_)
        ));
        assert_eq!(encode_checkpoint_bytes(&engine), checkpoint);
        let answer_meta = meta(&engine, A, id);
        outcome = submit_restoring(&mut engine, answer_meta, answer.clone(), mode);
        let after = encode_checkpoint_bytes(&engine);
        let retry = engine.submit_tracked(answer_meta, answer);
        assert!(retry.replayed);
        assert_eq!(retry.outcome, outcome);
        assert_eq!(encode_checkpoint_bytes(&engine), after);
    }
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    assert_eq!(
        engine.state().root_instance().players[&A].life.get(),
        if pay { 18 } else { 20 }
    );
    decode_checkpoint_bytes(&encode_checkpoint_bytes(&engine), pack).expect("mixed replay");
    engine
}

fn assert_corrupt_request_rejected(engine: &MagicEngine) {
    use vizier_magic_wire::state::{DiscardInstruction, EvaluationRequest};
    for mutation in 0..3 {
        let mut record = engine.serialization_record();
        let cursor = record.in_flight.as_mut().unwrap();
        let front = cursor
            .evaluation
            .as_mut()
            .unwrap()
            .requests
            .front_mut()
            .unwrap();
        let EvaluationRequest::RandomHandLife(request) = front else {
            panic!("typed random hand life request");
        };
        if mutation < 2 {
            request.player = if mutation == 0 { B } else { PlayerId(u32::MAX) };
        } else {
            *front = EvaluationRequest::Discard(DiscardInstruction {
                player: A,
                chooser: A,
                count: 1,
                only_if_drawn: false,
                revealed_spell_types: None,
            });
        }
        cursor.refresh_hash();
        assert!(
            MagicEngine::from_serialization_record(engine.card_pack().clone(), record).is_err()
        );
    }
}

#[test]
fn ordinary_discard_and_random_hand_life_keep_distinct_continuations() {
    for subject in ["Library Spell", "Library Device"] {
        for pay in [true, false] {
            let expected = sequence(subject, 64, ExecutionMode::Production, pay);
            for mode in [ExecutionMode::Production, ExecutionMode::Checked] {
                let actual = sequence(subject, 1, mode, pay);
                assert_eq!(actual.state(), expected.state());
                assert_eq!(actual.batches(), expected.batches());
            }
        }
    }
}

#[test]
fn random_hand_life_concession_clears_the_typed_request() {
    for subject in ["Library Spell", "Library Device"] {
        let (mut engine, pack, id) = ready_with_pack(subject, mixed_pack(subject), 4);
        engine.submit(meta(&engine, B, id), MagicCommand::PassPriority);
        let choice = engine.project(A).object_choice.expect("ordinary discard");
        let card = object(&engine, "Library Filler", ZoneKind::Hand);
        engine.submit(
            meta(&engine, A, id),
            MagicCommand::ChooseObject {
                decision_id: choice.id,
                decision_revision: choice.revision,
                object: card,
            },
        );
        assert!(matches!(
            engine
                .serialization_record()
                .in_flight
                .unwrap()
                .evaluation
                .unwrap()
                .requests
                .front(),
            Some(vizier_magic_wire::state::EvaluationRequest::RandomHandLife(
                _
            ))
        ));
        engine = decode_checkpoint_bytes(&encode_checkpoint_bytes(&engine), pack.clone()).unwrap();
        assert!(matches!(
            engine.submit(meta(&engine, A, 100), MagicCommand::Concede),
            MagicOutcome::Committed(_)
        ));
        assert!(engine.project(A).object_choice.is_none());
        decode_checkpoint_bytes(&encode_checkpoint_bytes(&engine), pack)
            .expect("concession replay");
    }
}
