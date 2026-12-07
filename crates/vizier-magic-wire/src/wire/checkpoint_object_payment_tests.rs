use super::*;

#[test]
fn checkpoint_restores_object_cost_choice_and_rejects_unknown_kind() {
    let pack = CardPack::from_json_lines(include_str!(
        "../../../../fixtures/cards/object-payment-quantity.jsonl"
    ))
    .expect("object payment pack");
    let definition = pack
        .id_for_oracle("00000000-0000-4000-8000-000000000954")
        .expect("source");
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId([6; 16]),
        [12; 32],
        pack.clone(),
        [(p1, vec![definition; 12]), (p2, vec![definition; 12])],
        1,
    )
    .expect("engine");
    let mut command = 1;
    let spell = object(&engine, definition, ZoneKind::Hand);
    commit_test_command(
        &mut engine,
        &mut command,
        p1,
        MagicCommand::CastSpell { object: spell },
    );
    commit_test_command(&mut engine, &mut command, p1, MagicCommand::PassPriority);
    commit_test_command(&mut engine, &mut command, p2, MagicCommand::PassPriority);
    let source = object(&engine, definition, ZoneKind::Battlefield);
    commit_test_command(
        &mut engine,
        &mut command,
        p1,
        MagicCommand::ActivateAbility {
            activation: crate::AbilityActivation {
                source,
                ability_ordinal: 0,
            },
        },
    );
    commit_test_command(&mut engine, &mut command, p1, MagicCommand::PassPriority);
    commit_test_command(&mut engine, &mut command, p2, MagicCommand::PassPriority);
    finish_current_turn(&mut engine, &mut command);
    finish_current_turn(&mut engine, &mut command);
    commit_test_command(&mut engine, &mut command, p1, MagicCommand::PassPriority);
    let outcome = engine.submit(
        player_meta(&engine, p2, command),
        MagicCommand::PassPriority,
    );
    let MagicOutcome::SuspendedObjectGroup(choice) = outcome else {
        panic!("cost choice: {outcome:?}");
    };
    assert_eq!(choice.kind, crate::ObjectGroupChoiceKind::CostPayment);
    assert_eq!(choice.candidates.len(), 1);
    let bytes = encode_checkpoint_bytes(&engine);
    let mut restored =
        decode_checkpoint_bytes(&bytes, pack.clone()).expect("object cost checkpoint");
    let mut compact = decode_checkpoint_bytes(
        &encode_compacted_checkpoint_bytes(&engine).expect("compact object cost checkpoint"),
        pack.clone(),
    )
    .expect("compact object cost restore");
    assert_eq!(
        restored.serialization_record(),
        engine.serialization_record()
    );
    assert_eq!(compact.state(), engine.state());
    for viewer in [p1, p2] {
        assert_eq!(compact.project(viewer), engine.project(viewer));
    }
    let answer = MagicCommand::ChooseObjectGroup {
        decision_id: choice.id,
        decision_revision: choice.expected_revision,
        objects: choice.candidates,
    };
    let expected = engine.submit(player_meta(&engine, p1, command), answer.clone());
    let actual = restored.submit(player_meta(&restored, p1, command), answer.clone());
    assert_eq!(
        compact.submit(player_meta(&compact, p1, command), answer),
        expected
    );
    assert!(matches!(actual, MagicOutcome::Committed(_)), "{actual:?}");
    assert_eq!(actual, expected);
    assert_eq!(restored.state(), engine.state());
    assert_eq!(compact.state(), engine.state());
    assert_eq!(restored.batches(), engine.batches());
    let mut encoded =
        private::PrivateCheckpoint::decode(bytes.as_slice()).expect("checkpoint proto");
    let Some(private::in_flight_action::Stage::ObjectGroupChoice(group)) =
        encoded.in_flight.as_mut().expect("choice").stage.as_mut()
    else {
        panic!("object group");
    };
    group.kind = 99;
    assert!(decode_checkpoint_bytes(&encoded.encode_to_vec(), pack).is_err());
}

#[test]
fn stored_floating_mana_assignments_round_trip() {
    let command = MagicCommand::ChoosePayment {
        decision_id: DecisionId(41),
        decision_revision: StateRevision(23),
        choice: crate::ManaPaymentChoice::Pay(crate::PaymentSelection {
            floating: vec![0, 0, 1],
            floating_assignments: vec![
                crate::FloatingManaAssignment {
                    pick: 1,
                    requirement: crate::state::CostComponentId(2),
                },
                crate::FloatingManaAssignment {
                    pick: 2,
                    requirement: crate::state::CostComponentId(0),
                },
            ],
            ..crate::PaymentSelection::default()
        }),
    };
    assert_eq!(
        decode_stored_command(encode_stored_command(&command)).expect("stored floating assignment"),
        command
    );
}
