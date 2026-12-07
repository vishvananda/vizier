use super::*;

#[test]
fn conceding_during_a_mulligan_choice_restores_without_reopening_the_choice() {
    for loser in [PlayerId(1), PlayerId(2)] {
        let mut engine = mulligan_tests::setup();
        let mut trace = Vec::new();
        for player in [PlayerId(1), PlayerId(2)] {
            let meta = player_meta(&engine, player, 1);
            let result = engine.submit(meta, MagicCommand::Mulligan);
            assert!(matches!(result, MagicOutcome::Committed(_)), "{result:?}");
            trace.push((meta, MagicCommand::Mulligan, result));
        }
        let choice = engine.pending_object_group_decision().unwrap();
        let answer = MagicCommand::ChooseObjectGroup {
            decision_id: choice.id,
            decision_revision: choice.expected_revision,
            objects: vec![choice.candidates[0]],
        };
        let answer_meta = player_meta(&engine, choice.player, 3);
        let mut restored =
            decode_checkpoint_bytes(&encode_checkpoint_bytes(&engine), fixture_pack())
                .expect("restore open mulligan choice");
        let meta = player_meta(&engine, loser, 2);
        let result = engine.submit(meta, MagicCommand::Concede);
        assert!(matches!(result, MagicOutcome::Committed(_)), "{result:?}");
        assert_eq!(restored.submit(meta, MagicCommand::Concede), result);
        trace.push((meta, MagicCommand::Concede, result.clone()));
        assert!(engine.pending_object_group_decision().is_none());
        assert_eq!(
            restored.serialization_record(),
            engine.serialization_record()
        );
        let bytes = encode_checkpoint_bytes(&engine);
        let mut restored =
            decode_checkpoint_bytes(&bytes, fixture_pack()).expect("terminal checkpoint");
        assert_eq!(restored.submit(meta, MagicCommand::Concede), result);
        assert_eq!(encode_checkpoint_bytes(&restored), bytes);
        assert!(matches!(
            restored.submit(answer_meta, answer),
            MagicOutcome::Rejected(_)
        ));
        assert!(restored.pending_object_group_decision().is_none());
        let mut audit = mulligan_tests::setup();
        for (meta, command, result) in trace {
            assert_eq!(audit.submit(meta, command), result);
        }
        assert_eq!(audit.serialization_record(), engine.serialization_record());
    }
}

#[test]
fn concessions_round_trip_public_commands_and_terminal_checkpoints() {
    let encoded = crate::encode_command(&MagicCommand::Concede, |_| None).unwrap();
    assert_eq!(
        crate::decode_command(encoded, |_| None, &[]).unwrap(),
        MagicCommand::Concede
    );
    for loser in [PlayerId(1), PlayerId(2)] {
        for during_opening in [false, true] {
            let mut engine = mulligan_tests::setup();
            if !during_opening {
                for player in [PlayerId(1), PlayerId(2)] {
                    let outcome = engine.submit(
                        player_meta(&engine, player, 1),
                        MagicCommand::KeepOpeningHand,
                    );
                    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
                }
            }
            let mut restored =
                decode_checkpoint_bytes(&encode_checkpoint_bytes(&engine), fixture_pack())
                    .expect("checkpoint before concession");
            let meta = player_meta(&engine, loser, 2);
            let outcome = engine.submit(meta, MagicCommand::Concede);
            assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
            assert_eq!(restored.submit(meta, MagicCommand::Concede), outcome);
            assert_eq!(
                restored.serialization_record(),
                engine.serialization_record()
            );
            let crate::state::MatchStatus::Ended {
                outcomes, reason, ..
            } = engine.state().status()
            else {
                panic!("concession must end the two-player root game");
            };
            assert_eq!(*reason, crate::state::EndReason::Concession);
            assert!(
                outcomes.iter().any(|result| result.player == loser
                    && result.result == crate::state::WinLossDraw::Loss)
            );
            let bytes = encode_checkpoint_bytes(&engine);
            let mut restored = decode_checkpoint_bytes(&bytes, fixture_pack())
                .expect("checkpoint after concession");
            assert_eq!(encode_checkpoint_bytes(&restored), bytes);
            assert_eq!(restored.submit(meta, MagicCommand::Concede), outcome);
            assert_eq!(encode_checkpoint_bytes(&restored), bytes);
            let record = engine.serialization_record();
            assert_eq!(
                MagicEngine::production_replay(record.initial_state, &record.batches).unwrap(),
                *engine.state()
            );
        }
    }
}
