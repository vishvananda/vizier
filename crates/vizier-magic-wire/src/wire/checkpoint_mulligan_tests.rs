use super::*;
use crate::{
    MTG_WIRE_SCHEMA_VERSION, PROJECTION_EPOCH_INITIAL, decode_command, decode_view, encode_command,
    encode_view,
};

pub(super) fn setup() -> MagicEngine {
    let pack = fixture_pack();
    let mountain = pack.id_for_oracle(MOUNTAIN).unwrap();
    let bolt = pack.id_for_oracle(BOLT).unwrap();
    let deck = (0..12)
        .map(|index| if index % 2 == 0 { mountain } else { bolt })
        .collect::<Vec<_>>();
    MagicEngine::new_shuffled_complete_match(
        MatchId([6; 16]),
        [73; 32],
        pack,
        [(PlayerId(1), deck.clone()), (PlayerId(2), deck)],
        3,
    )
    .unwrap()
}

fn checkpoint(engine: &MagicEngine) -> MagicEngine {
    let restored = decode_checkpoint_bytes(&encode_checkpoint_bytes(engine), fixture_pack())
        .expect("mulligan checkpoint");
    assert_eq!(
        restored.serialization_record(),
        engine.serialization_record()
    );
    restored
}

#[test]
fn checkpoint_mulligan_choices_restore_and_command_replay_matches() {
    let mut engine = setup();
    let mut trace = Vec::new();
    for player in [PlayerId(1), PlayerId(2)] {
        let command_meta = player_meta(&engine, player, u64::from(player.0));
        let outcome = engine.submit(command_meta, MagicCommand::Mulligan);
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
        trace.push((command_meta, MagicCommand::Mulligan, outcome));
        engine = checkpoint(&engine);
    }
    for player in [PlayerId(1), PlayerId(2)] {
        let choice = engine.pending_object_group_decision().unwrap();
        assert_eq!(choice.player, player);
        assert_eq!(choice.kind, crate::ObjectGroupChoiceKind::OpeningHandBottom);
        assert!(choice.ordered);
        let command_meta = player_meta(&engine, player, 2);
        let command = MagicCommand::ChooseObjectGroup {
            decision_id: choice.id,
            decision_revision: choice.expected_revision,
            objects: vec![choice.candidates[0]],
        };
        let outcome = engine.submit(command_meta, command.clone());
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
        trace.push((command_meta, command.clone(), outcome.clone()));
        engine = checkpoint(&engine);
        let before = engine.serialization_record();
        assert_eq!(engine.submit(command_meta, command), outcome);
        assert_eq!(engine.serialization_record(), before);
    }
    for player in [PlayerId(1), PlayerId(2)] {
        let command_meta = player_meta(&engine, player, u64::from(player.0) + 10);
        let outcome = engine.submit(command_meta, MagicCommand::KeepOpeningHand);
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
        trace.push((command_meta, MagicCommand::KeepOpeningHand, outcome));
        engine = checkpoint(&engine);
    }
    let mut audit = setup();
    for (meta, command, outcome) in trace {
        assert_eq!(audit.submit(meta, command), outcome);
    }
    assert_eq!(audit.serialization_record(), engine.serialization_record());
}

#[test]
fn mulligan_boundary_requires_known_state_and_choice_tags() {
    let mut engine = setup();
    for player in [PlayerId(1), PlayerId(2)] {
        let outcome = engine.submit(
            player_meta(&engine, player, u64::from(player.0)),
            MagicCommand::Mulligan,
        );
        assert!(matches!(outcome, MagicOutcome::Committed(_)));
    }
    let bytes = encode_checkpoint_bytes(&engine);
    let original = private::PrivateCheckpoint::decode(bytes.as_slice()).unwrap();
    let mut missing = original.clone();
    missing.state.as_mut().unwrap().instances[0].players[0]
        .value
        .as_mut()
        .unwrap()
        .opening_hand = None;
    assert!(decode_checkpoint_bytes(&missing.encode_to_vec(), fixture_pack()).is_err());
    for (status, count) in [(0, 1), (99, 1), (4, 0), (1, 4)] {
        let mut corrupt = original.clone();
        let opening = corrupt.state.as_mut().unwrap().instances[0].players[0]
            .value
            .as_mut()
            .unwrap()
            .opening_hand
            .as_mut()
            .unwrap();
        opening.status = status;
        opening.mulligans_taken = count;
        assert!(decode_checkpoint_bytes(&corrupt.encode_to_vec(), fixture_pack()).is_err());
    }
    let mut unknown = original.clone();
    let private::in_flight_action::Stage::ObjectGroupChoice(choice) =
        unknown.in_flight.as_mut().unwrap().stage.as_mut().unwrap()
    else {
        panic!("choice")
    };
    choice.kind = 900;
    assert!(decode_checkpoint_bytes(&unknown.encode_to_vec(), fixture_pack()).is_err());
    let mut forged = original;
    forged.in_flight.as_mut().unwrap().subject = Some(
        private::in_flight_action::Subject::TurnBoundary(private::InFlightTurnBoundarySubject {}),
    );
    assert!(decode_checkpoint_bytes(&forged.encode_to_vec(), fixture_pack()).is_err());
    let action = encode_command(&MagicCommand::Mulligan, |_| None).unwrap();
    assert_eq!(
        decode_command(action, |_| None, &[]).unwrap(),
        MagicCommand::Mulligan
    );
    let view = engine.project(PlayerId(1));
    let mut encoded = encode_view(&view, PROJECTION_EPOCH_INITIAL);
    assert_eq!(decode_view(encoded.clone()).unwrap(), view);
    encoded.schema_version = MTG_WIRE_SCHEMA_VERSION - 1;
    assert!(decode_view(encoded).is_err());
}
