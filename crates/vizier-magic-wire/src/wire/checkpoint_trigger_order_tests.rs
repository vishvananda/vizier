use super::*;

#[test]
fn checkpoint_trigger_order_restores_projection_answers_and_retry_metadata() {
    // Mana is irrelevant to this private-codec case; card-level tests keep the canonical cost.
    let cards = include_str!("../../../../fixtures/cards/token-counter-conversion.jsonl")
        .replace("\"mana_cost\":\"{6}\"", "\"mana_cost\":\"{0}\"")
        .replace("\"name\":\"Tetravus\"", "\"name\":\"Checkpoint Construct\"");
    let pack = CardPack::from_json_lines(&cards).expect("pack");
    let definition = pack.id_for_name("Checkpoint Construct").expect("source");
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId([6; 16]),
        [12; 32],
        pack.clone(),
        [
            (PlayerId(1), vec![definition; 12]),
            (PlayerId(2), vec![definition; 12]),
        ],
        1,
    )
    .expect("engine");
    let mut command = 1;
    let source = object(&engine, definition, ZoneKind::Hand);
    commit_test_command(
        &mut engine,
        &mut command,
        PlayerId(1),
        MagicCommand::CastSpell { object: source },
    );
    commit_test_command(
        &mut engine,
        &mut command,
        PlayerId(1),
        MagicCommand::PassPriority,
    );
    commit_test_command(
        &mut engine,
        &mut command,
        PlayerId(2),
        MagicCommand::PassPriority,
    );
    finish_current_turn(&mut engine, &mut command);
    finish_current_turn(&mut engine, &mut command);
    let pending = engine.pending_trigger_order_decision().expect("order");
    let bytes = encode_checkpoint_bytes(&engine);
    let mut restored = decode_checkpoint_bytes(&bytes, pack.clone()).expect("ordering checkpoint");
    let mut compact = decode_checkpoint_bytes(
        &encode_compacted_checkpoint_bytes(&engine).expect("compact ordering checkpoint"),
        pack.clone(),
    )
    .expect("compact ordering restore");
    assert_eq!(
        engine.serialization_record(),
        restored.serialization_record()
    );
    assert_eq!(compact.state(), engine.state());
    for viewer in [PlayerId(1), PlayerId(2)] {
        assert_eq!(compact.project(viewer), engine.project(viewer));
    }
    let visible = engine.project(PlayerId(1)).trigger_order.expect("visible");
    let encoded = crate::wire::trigger_order::encode_decision(&visible);
    assert_eq!(
        crate::wire::trigger_order::decode_decision(encoded.clone()).expect("request"),
        visible
    );
    let mut invalid = encoded;
    let wire::typed_decision::Request::TriggerOrder(request) =
        invalid.request.as_mut().expect("request")
    else {
        panic!("order");
    };
    request.candidates[1].option_id = 1;
    assert!(crate::wire::trigger_order::decode_decision(invalid).is_err());
    let mut ids = pending.candidates.clone();
    ids.reverse();
    let answer = pending.choose(ids).expect("answer");
    let wire_answer = crate::encode_trigger_order_selection(&answer).expect("encode answer");
    assert_eq!(
        crate::decode_trigger_order_selection(wire_answer).expect("decode answer"),
        answer
    );
    let meta = player_meta(&engine, pending.player, command - 1);
    let outcome = engine.submit(meta, answer.clone());
    assert!(matches!(outcome, MagicOutcome::Committed(_)));
    restored.set_work_budget(1).unwrap();
    let yielded = restored.submit_tracked(meta, answer.clone());
    assert!(matches!(yielded.outcome, MagicOutcome::WorkYield(_)));
    restored = decode_checkpoint_bytes(&encode_checkpoint_bytes(&restored), pack.clone())
        .expect("answer-owned placement work");
    assert!(restored.submit_tracked(meta, answer.clone()).replayed);
    assert_eq!(restored.resume_work_tracked().unwrap().outcome, outcome);
    assert_eq!(compact.submit(meta, answer.clone()), outcome);
    assert_eq!(compact.state(), engine.state());
    let mut restored = decode_checkpoint_bytes(&encode_checkpoint_bytes(&restored), pack.clone())
        .expect("completed order checkpoint");
    assert!(restored.submit_tracked(meta, answer).replayed);
    assert_eq!(restored.state(), engine.state());
    for damage in 0..3 {
        let mut record = private::PrivateCheckpoint::decode(bytes.as_slice()).expect("private");
        let cursor = record.in_flight.as_mut().expect("cursor");
        if damage == 0 {
            let private::in_flight_action::Stage::TriggerOrder(order) =
                cursor.stage.as_mut().expect("stage")
            else {
                panic!("order");
            };
            order.candidates.reverse();
        } else if damage == 1 {
            cursor.subject = Some(private::in_flight_action::Subject::TurnBoundary(
                private::InFlightTurnBoundarySubject {},
            ));
        } else {
            cursor.decision_revision.as_mut().expect("revision").value += 1;
        }
        assert!(decode_checkpoint_bytes(&record.encode_to_vec(), pack.clone()).is_err());
    }
}
