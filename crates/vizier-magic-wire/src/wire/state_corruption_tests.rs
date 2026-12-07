use super::*;

#[test]
fn normal_turn_cursor_is_required_hashed_and_independent_of_the_active_player() {
    let state = new_state();
    let address = state.scheduler.runnable[0];
    let mut extra = state.clone();
    extra
        .instances
        .get_mut(address.game)
        .unwrap()
        .flows
        .get_mut(address.flow)
        .unwrap()
        .turn
        .normal_turn_player = PlayerId(2);
    assert_ne!(state.canonical_hash(), extra.canonical_hash());
    assert_eq!(round_trip(&extra), extra);
    let turn = &mut extra
        .instances
        .get_mut(address.game)
        .unwrap()
        .flows
        .get_mut(address.flow)
        .unwrap()
        .turn;
    let mut encoded = crate::wire::topology::encode_turn(turn);
    assert_eq!(round_trip(&extra), extra);
    encoded.normal_turn_player = None;
    assert!(crate::wire::topology::decode_turn(encoded).is_err());
    extra
        .instances
        .get_mut(address.game)
        .unwrap()
        .flows
        .get_mut(address.flow)
        .unwrap()
        .turn
        .normal_turn_player = PlayerId(99);
    assert_wire_invalid(&extra);
}

#[test]
fn departed_turn_player_is_required_exclusive_hashed_and_validated() {
    use vizier_magic::state::{PlayerParticipation, TurnPlayer};
    let mut state = new_state();
    let address = state.scheduler.runnable[0];
    let game = state.instances.get_mut(address.game).unwrap();
    let turn = &mut game.flows.get_mut(address.flow).unwrap().turn;
    turn.player = TurnPlayer::Departed(PlayerId(1));
    assert_wire_invalid(&state);
    state
        .instances
        .get_mut(address.game)
        .unwrap()
        .players
        .get_mut(&PlayerId(1))
        .unwrap()
        .participation = PlayerParticipation::Conceded { event: EventSeq(0) };
    assert_eq!(round_trip(&state), state);
    let turn = &state
        .instances
        .get(address.game)
        .unwrap()
        .flows
        .get(address.flow)
        .unwrap()
        .turn;
    let encoded = crate::wire::topology::encode_turn(turn);
    assert!(encoded.active_player.is_none());
    assert_eq!(encoded.departed_turn_player.as_ref().unwrap().value, 1);
    let mut neither = encoded.clone();
    neither.departed_turn_player = None;
    assert!(crate::wire::topology::decode_turn(neither).is_err());
    let mut both = encoded;
    both.active_player = both.departed_turn_player;
    assert!(crate::wire::topology::decode_turn(both).is_err());
    let before = state.canonical_hash();
    state
        .instances
        .get_mut(address.game)
        .unwrap()
        .flows
        .get_mut(address.flow)
        .unwrap()
        .turn
        .player = TurnPlayer::Active(PlayerId(1));
    assert_ne!(state.canonical_hash(), before);
}

#[test]
fn complete_graph_corruptions_are_rejected_before_restore() {
    let mut state = new_state();
    let game = state.root_game;
    state
        .instances
        .get_mut(game)
        .expect("game")
        .players
        .get_mut(&PlayerId(1))
        .expect("player")
        .counters
        .insert(crate::state::CounterKindId(1), (-1_i64).into());
    assert_wire_invalid(&state);

    let mut state = new_state();
    let object = add_permanent(&mut state, PlayerId(1));
    let ObjectRole::Permanent(permanent) =
        &mut state.objects_mut().get_mut(object).expect("object").role
    else {
        unreachable!("created permanent")
    };
    permanent.last_declared_attacker_turn = Some(TurnId(2));
    assert_wire_invalid(&state);

    let mut state = new_state();
    let game = state.root_game;
    let hand = state.instances.get(game).expect("game").players[&PlayerId(1)]
        .regions
        .hand;
    let object = add_virtual(
        &mut state,
        PlayerId(1),
        ObjectLocation {
            region: hand,
            container: None,
        },
    );
    state.objects_mut().get_mut(object).expect("object").role =
        ObjectRole::Permanent(PermanentState {
            base_controller: PlayerId(1),
            controlled_since: Timestamp(0),
            tapped: false,
            tap_state_epoch: Timestamp(0),
            phased_out: false,
            damage: DamageState {
                marked: 0_i64.into(),
                deathtouch_sources: Vec::new(),
                last_marked_at: None,
            },
            battlefield_timestamp: Timestamp(0),
            last_declared_attacker_turn: None,
        });
    assert_wire_invalid(&state);

    let mut state = new_state();
    let game = state.root_game;
    state
        .relations_mut()
        .insert_with(|id| RelationState {
            id,
            game,
            kind: RelationKind::Goad,
            from: RelationEndpoint::Player(PlayerId(1)),
            to: RelationEndpoint::Player(PlayerId(2)),
            source: RulesSource::Rule(RuleTag(1)),
            created_at: Timestamp(0),
            duration: Duration::Permanent,
        })
        .expect("relation");
    assert_wire_invalid(&state);

    let mut state = new_state();
    let parent_flow = state.scheduler.runnable[0].flow;
    let root_game = state.root_game;
    state.instances.get_mut(root_game).expect("root").parent =
        Some(crate::state::SuspendedParent {
            game: state.root_game,
            flow: parent_flow,
            continuation: crate::state::ContinuationId(1),
        });
    assert_wire_invalid(&state);

    let mut state = new_state();
    state.scheduler.next_ticket = 1;
    assert_wire_invalid(&state);
}

#[test]
fn invalid_version_and_hash_are_rejected() {
    let state = new_state();
    let mut message = wire::MagicStateSnapshot::decode(encode_snapshot_bytes(&state).as_slice())
        .expect("wire snapshot");
    message.header.as_mut().expect("header").state_codec_version =
        crate::state::MTG_STATE_CODEC_VERSION.0 - 1;
    assert_eq!(
        decode_snapshot_bytes(&message.encode_to_vec())
            .expect_err("version")
            .kind,
        WireErrorKind::UnsupportedVersion
    );

    message.header.as_mut().expect("header").state_codec_version =
        crate::state::MTG_STATE_CODEC_VERSION.0;
    message.state_hash.as_mut().expect("hash").value[0] ^= 1;
    assert_eq!(
        decode_snapshot_bytes(&message.encode_to_vec())
            .expect_err("hash")
            .kind,
        WireErrorKind::HashMismatch
    );
}

#[test]
fn committed_snapshot_rejects_in_flight_execution() {
    let state = new_state();
    let mut message = wire::MagicStateSnapshot::decode(encode_snapshot_bytes(&state).as_slice())
        .expect("wire snapshot");
    let root = &mut message.instances[0];
    let flow = root
        .flow_slots
        .iter()
        .find_map(|slot| slot.value.as_ref().and_then(|flow| flow.id))
        .expect("root flow");
    root.execution = Some(wire::ExecutionState {
        kind: Some(wire::execution_state::Kind::Boundary(
            wire::BoundaryExecution {
                flow: Some(flow),
                stage: 1,
            },
        )),
    });

    assert_eq!(
        decode_snapshot_bytes(&message.encode_to_vec())
            .expect_err("in-flight execution")
            .kind,
        WireErrorKind::InFlightState
    );
}

#[test]
fn private_snapshot_rng_is_authenticated_for_match() {
    let state = new_state();
    let mut message = wire::MagicStateSnapshot::decode(encode_snapshot_bytes(&state).as_slice())
        .expect("wire snapshot");

    assert_eq!(
        {
            message
                .header
                .as_mut()
                .expect("header")
                .match_id
                .as_mut()
                .expect("match ID")
                .value = vec![5; 16];
            decode_snapshot_bytes(&message.encode_to_vec())
        }
        .expect_err("wrong match")
        .kind,
        WireErrorKind::CommitmentMismatch
    );

    message
        .header
        .as_mut()
        .expect("header")
        .match_id
        .as_mut()
        .expect("match ID")
        .value = MATCH_ID.0.to_vec();
    message.rng.as_mut().expect("rng").key[0] ^= 1;
    assert_eq!(
        decode_snapshot_bytes(&message.encode_to_vec())
            .expect_err("altered key")
            .kind,
        WireErrorKind::CommitmentMismatch
    );
}

#[test]
fn changed_state_with_original_hash_is_rejected() {
    let state = new_state();
    let mut message = wire::MagicStateSnapshot::decode(encode_snapshot_bytes(&state).as_slice())
        .expect("wire snapshot");
    message.instances[0].players[0]
        .value
        .as_mut()
        .expect("player")
        .life = 19;

    assert_eq!(
        decode_snapshot_bytes(&message.encode_to_vec())
            .expect_err("changed state")
            .kind,
        WireErrorKind::HashMismatch
    );
}
