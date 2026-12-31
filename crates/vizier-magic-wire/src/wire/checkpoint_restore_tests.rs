#[test]
fn compact_checkpoint_preserves_state_view_and_duplicate_outcome() {
    let pack = fixture_pack();
    let mountain = pack.id_for_oracle(MOUNTAIN).expect("mountain");
    let mut engine = MagicEngine::new_configured(
        MatchId([6; 16]),
        [31; 32],
        pack.clone(),
        [
            (PlayerId(1), vec![mountain, mountain]),
            (PlayerId(2), vec![mountain, mountain]),
        ],
        2,
        3,
    )
    .expect("engine");
    let command = MagicCommand::PlayLand {
        object: object(&engine, mountain, ZoneKind::Hand),
    };
    let opening = meta(&engine, 1);
    let applied = engine.submit_tracked(opening, command.clone());
    assert!(matches!(applied.outcome, MagicOutcome::Committed(_)));
    let checkpoint =
        private::PrivateCheckpoint::decode(encode_checkpoint_bytes(&engine).as_slice())
            .expect("journal checkpoint");
    let mut missing_commit = checkpoint.clone();
    missing_commit.had_committed_batch = None;
    let mut missing_priority = checkpoint.clone();
    missing_priority.last_priority_grant_cause = None;
    let mut missing_budget = checkpoint;
    missing_budget.work_budget = 0;
    for (legacy, expected_field) in vec![
        (missing_commit, "checkpoint.had_committed_batch"),
        (missing_priority, "checkpoint.last_priority_grant_cause"),
        (missing_budget, "checkpoint.work_budget"),
    ]
    .into_boxed_slice()
    {
        let error = decode_checkpoint_bytes(&legacy.encode_to_vec(), pack.clone())
            .err()
            .expect("omitted checkpoint field is refused");
        assert_eq!(error.field, expected_field);
    }
    let compact = encode_compacted_checkpoint_bytes(&engine).expect("compact checkpoint");
    let encoded = private::PrivateCheckpoint::decode(compact.as_slice()).expect("private proto");
    assert!(encoded.current_state_is_base);
    assert!(encoded.batches.is_empty());
    let mut restored = decode_checkpoint_bytes(&compact, pack.clone()).expect("restore");
    assert_eq!(restored.state(), engine.state());
    assert_eq!(
        restored.serialization_record().initial_state,
        engine.serialization_record().initial_state
    );
    for viewer in [PlayerId(1), PlayerId(2)] {
        assert_eq!(restored.project(viewer), engine.project(viewer));
    }
    let replayed = restored.submit_tracked(opening, command);
    assert!(replayed.replayed);
    assert_eq!(replayed.outcome, applied.outcome);
    let next = meta(&engine, 2);
    let expected = engine.submit(next, MagicCommand::PassPriority);
    assert_eq!(restored.submit(next, MagicCommand::PassPriority), expected);
    let tail = restored.serialization_record();
    assert!(tail.journal_base_state.is_some());
    assert_eq!(tail.batches.len(), 1);
    let round_trip = decode_checkpoint_bytes(&encode_checkpoint_bytes(&restored), pack)
        .expect("journal-tail checkpoint");
    assert_eq!(round_trip.state(), restored.state());

    let mut invalid = encoded.clone();
    invalid.batches =
        private::PrivateCheckpoint::decode(encode_checkpoint_bytes(&engine).as_slice())
            .expect("full checkpoint")
            .batches;
    assert_eq!(
        decode_checkpoint_bytes(&invalid.encode_to_vec(), engine.card_pack().clone())
            .err()
            .expect("mixed checkpoint rejected")
            .kind,
        WireErrorKind::InvalidDomain
    );
    let mut invalid = encoded;
    invalid.last_priority_grant_cause = Some(99);
    assert_eq!(
        decode_checkpoint_bytes(&invalid.encode_to_vec(), engine.card_pack().clone())
            .err()
            .expect("invalid cause rejected")
            .kind,
        WireErrorKind::InvalidEnum
    );
    invalid.last_priority_grant_cause = Some(1);
    invalid.had_committed_batch = Some(false);
    assert_eq!(
        decode_checkpoint_bytes(&invalid.encode_to_vec(), engine.card_pack().clone())
            .err()
            .expect("false completeness rejected")
            .kind,
        WireErrorKind::InvalidDomain
    );
}

#[test]
fn checkpoint_restores_resumable_state_based_work() {
    let pack = fixture_pack();
    let mountain = pack.id_for_oracle(MOUNTAIN).expect("mountain");
    let bolt = pack.id_for_oracle(BOLT).expect("bolt");
    let mut engine = MagicEngine::new_configured(
        MatchId([6; 16]),
        [21; 32],
        pack.clone(),
        [
            (PlayerId(1), vec![bolt, mountain]),
            (PlayerId(2), vec![mountain, mountain]),
        ],
        2,
        3,
    )
    .expect("engine");
    cast_bolt_at_second_player(&mut engine, mountain, bolt);
    let mut command_id = 3;
    commit_test_command(
        &mut engine,
        &mut command_id,
        PlayerId(1),
        MagicCommand::PassPriority,
    );
    let mut uninterrupted = engine.clone();
    engine.set_work_budget(1).expect("one iteration per slice");
    let resolution_meta = player_meta(&engine, PlayerId(2), 4);
    let safe_state = engine.state().clone();

    let yielded = engine.submit_tracked(resolution_meta, MagicCommand::PassPriority);
    assert!(matches!(yielded.outcome, MagicOutcome::WorkYield(_)));
    assert_eq!(engine.state(), &safe_state);
    let bytes = encode_checkpoint_bytes(&engine);
    let compact = encode_compacted_checkpoint_bytes(&engine).expect("compact pending work");
    let mut compact_restored =
        decode_checkpoint_bytes(&compact, pack.clone()).expect("compact work restore");
    assert_eq!(compact_restored.state(), engine.state());
    let concession = player_meta(&engine, PlayerId(1), 5);
    for _ in 0..2 {
        let submission = engine.submit_tracked(concession, MagicCommand::Concede);
        assert_eq!(
            submission.outcome,
            MagicOutcome::Rejected(vizier_magic::CommandRejection::DecisionPending)
        );
        assert!(!submission.replayed);
        assert_eq!(encode_checkpoint_bytes(&engine), bytes);
    }
    let checkpoint = private::PrivateCheckpoint::decode(bytes.as_slice()).expect("checkpoint");
    assert_pending_flow_scope(&checkpoint, &pack);
    for field in 0..5 {
        let mut corrupt = checkpoint.clone();
        match field {
            0 => corrupt.boundary_work = None,
            1 => corrupt.work_budget = 2,
            2 => {
                corrupt
                    .boundary_work
                    .as_mut()
                    .expect("boundary work")
                    .completed_slices += 1;
            }
            3 => {
                corrupt
                    .boundary_work
                    .as_mut()
                    .and_then(|work| work.parent.as_mut())
                    .expect("boundary parent")
                    .value += 1;
            }
            4 => {
                corrupt.boundary_work.as_mut().expect("boundary work").stage =
                    vizier_protocol::vizier::mtg::v2::BoundaryStage::SubgameReturn as i32;
            }
            _ => unreachable!(),
        }
        let Err(error) = decode_checkpoint_bytes(&corrupt.encode_to_vec(), pack.clone()) else {
            panic!("inconsistent boundary work was accepted");
        };
        assert_eq!(error.kind, crate::WireErrorKind::InvalidBoundaryWork);
    }
    let mut restored = decode_checkpoint_bytes(&bytes, pack).expect("work checkpoint");
    assert_eq!(encode_checkpoint_bytes(&restored), bytes);
    assert_eq!(
        restored.serialization_record(),
        engine.serialization_record()
    );
    assert_eq!(restored.state(), &safe_state);

    let resumed = restored
        .resume_work_tracked()
        .expect("restored continuation");
    let compact_resumed = compact_restored
        .resume_work_tracked()
        .expect("compact continuation");
    let expected = uninterrupted.submit(resolution_meta, MagicCommand::PassPriority);
    assert_eq!(resumed.outcome, expected);
    assert_eq!(compact_resumed.outcome, expected);
    assert_eq!(restored.state(), uninterrupted.state());
    assert_eq!(compact_restored.state(), uninterrupted.state());
    assert_eq!(restored.batches(), uninterrupted.batches());
    let before = restored.state().clone();
    let retried = restored.submit_tracked(concession, MagicCommand::Concede);
    assert_eq!(
        retried.outcome,
        MagicOutcome::Rejected(vizier_magic::CommandRejection::StaleRevision)
    );
    assert!(!retried.replayed);
    assert_eq!(restored.state(), &before);
}

fn assert_pending_flow_scope(checkpoint: &private::PrivateCheckpoint, pack: &CardPack) {
    for field in 0..5 {
        let mut corrupt = checkpoint.clone();
        let (address, owner_field, invalid_kind) = if let Some(action) = &mut corrupt.in_flight {
            (
                &mut action.address,
                "in_flight.address",
                crate::WireErrorKind::InvalidInFlight,
            )
        } else {
            let work = corrupt.boundary_work.as_mut().expect("pending work");
            (
                &mut work.address,
                "boundary_work.address",
                crate::WireErrorKind::InvalidBoundaryWork,
            )
        };
        assert!(address.is_some(), "the codec must preserve the flow owner");
        match field {
            0 => *address = None,
            1 => address.as_mut().unwrap().game = None,
            2 => address.as_mut().unwrap().flow = None,
            3 => address.as_mut().unwrap().game.as_mut().unwrap().value += 99,
            4 => address.as_mut().unwrap().flow.as_mut().unwrap().generation += 1,
            _ => unreachable!(),
        }
        let error = decode_checkpoint_bytes(&corrupt.encode_to_vec(), pack.clone())
            .err()
            .expect("a pending command cannot infer or change its flow owner");
        assert_eq!(
            error.kind,
            if field < 3 {
                crate::WireErrorKind::MissingField
            } else {
                invalid_kind
            }
        );
        if field == 0 {
            assert_eq!(error.field, owner_field);
        }
    }
}

#[test]
fn checkpoint_rejects_every_frozen_header_mismatch() {
    let pack = fixture_pack();
    let mountain = pack.id_for_oracle(MOUNTAIN).expect("mountain");
    let engine = MagicEngine::new(
        MatchId([6; 16]),
        [1; 32],
        pack.clone(),
        [(PlayerId(1), vec![mountain]), (PlayerId(2), vec![mountain])],
    )
    .expect("engine");
    let message = private::PrivateCheckpoint::decode(encode_checkpoint_bytes(&engine).as_slice())
        .expect("checkpoint message");

    for field in 0..11 {
        let mut corrupt = message.clone();
        let header = corrupt
            .state
            .as_mut()
            .and_then(|state| state.header.as_mut())
            .expect("header");
        match field {
            0 => header.match_id.as_mut().expect("match ID").value[0] ^= 1,
            1 => header.engine_build.as_mut().expect("engine hash").value[0] ^= 1,
            2 => header.ruleset_hash.as_mut().expect("rules hash").value[0] ^= 1,
            3 => header.cardpack_hash.as_mut().expect("cardpack hash").value[0] ^= 1,
            4 => header.format_hash.as_mut().expect("format hash").value[0] ^= 1,
            5 => header
                .extension_hashes
                .push(core::Hash256 { value: vec![5; 32] }),
            6 => header.rng_algorithm += 1,
            7 => header.state_codec_version += 1,
            8 => header.event_codec_version += 1,
            9 => header.state_hash_profile += 1,
            10 => header.state_codec_version -= 1,
            _ => unreachable!(),
        }
        assert!(
            decode_checkpoint_bytes(&corrupt.encode_to_vec(), pack.clone()).is_err(),
            "field {field}"
        );
    }
}

#[test]
fn checkpoint_carries_the_rules_history_and_the_event_that_changed_it() {
    // Bolt's damage to a player is recorded as it happens; the recorded fact
    // and the event that recorded it both survive a checkpoint.
    let pack = fixture_pack();
    let mountain = pack.id_for_oracle(MOUNTAIN).expect("mountain");
    let bolt = pack.id_for_oracle(BOLT).expect("bolt");
    let mut engine = MagicEngine::new_configured(
        MatchId([6; 16]),
        [21; 32],
        pack.clone(),
        [
            (PlayerId(1), vec![bolt, mountain]),
            (PlayerId(2), vec![mountain, mountain]),
        ],
        2,
        3,
    )
    .expect("engine");
    cast_bolt_at_second_player(&mut engine, mountain, bolt);
    let mut command_id = 3;
    for player in [PlayerId(1), PlayerId(2)] {
        commit_test_command(
            &mut engine,
            &mut command_id,
            player,
            MagicCommand::PassPriority,
        );
    }
    assert!(
        !engine
            .state()
            .active_instance()
            .rules_history
            .facts
            .is_empty()
    );
    assert!(engine.batches().iter().any(|batch| {
        batch.events.iter().any(|event| {
            matches!(
                event.kind,
                vizier_magic::state::MagicEventKind::RulesHistoryChanged { .. }
                    | vizier_magic::state::MagicEventKind::RulesHistoryAppended { .. }
            )
        })
    }));
    let bytes = encode_checkpoint_bytes(&engine);
    let restored = decode_checkpoint_bytes(&bytes, pack).expect("checkpoint");
    assert_eq!(restored.state(), engine.state());
    assert_eq!(restored.batches(), engine.batches());
    assert_eq!(encode_checkpoint_bytes(&restored), bytes);

    // The state payload itself is authoritative and unredacted. Decoding it
    // does not need any of the checkpoint's historical event batches.
    let checkpoint = private::PrivateCheckpoint::decode(bytes.as_slice()).expect("wire");
    let state = decode_state(checkpoint.state.expect("state")).expect("state payload");
    assert_eq!(&state, engine.state());
    assert_eq!(
        state.active_instance().rules_history,
        engine.state().active_instance().rules_history
    );
}

#[test]
fn authoritative_state_snapshot_keeps_hidden_rules_history_without_a_journal() {
    use crate::state::{HistoryFact, HistoryFactKind, HistorySpan, MagicState, ObjectReference};
    use vizier_core::ValidateDomain;

    let pack = fixture_pack();
    let mountain = pack.id_for_oracle(MOUNTAIN).expect("mountain");
    let bolt = pack.id_for_oracle(BOLT).expect("bolt");
    let engine = MagicEngine::new_configured(
        MatchId([6; 16]),
        [21; 32],
        pack.clone(),
        [
            (PlayerId(1), vec![mountain, mountain]),
            (PlayerId(2), vec![bolt, mountain]),
        ],
        2,
        3,
    )
    .expect("engine");
    let state = engine.state();
    let address = state.active_flow_address();
    let turn = state
        .active_instance()
        .flows
        .get(address.flow)
        .expect("active flow")
        .turn
        .turn;
    let opponent_hand = state.active_instance().players[&PlayerId(2)].regions.hand;
    let hidden_card = state
        .active_objects()
        .find_map(|(id, object)| (object.location.region == opponent_hand).then_some(id))
        .expect("opponent hand card");
    let fact = HistoryFact {
        flow: address.flow,
        turn,
        span: HistorySpan::Turn,
        kind: HistoryFactKind::Drew {
            player: PlayerId(2),
            card: Some(ObjectReference::Live(hidden_card)),
            ordinal: 1,
        },
    };
    let mut record = state.serialization_record();
    record
        .instances
        .get_mut(address.game)
        .expect("active instance")
        .rules_history
        .record(fact.clone());
    let state = MagicState::from_serialization_record(record);
    state.validate().expect("complete authoritative state");

    // The standalone state codec has no event batches or recipient projection.
    // It must retain the exact opponent-hand object, not the public view's
    // redacted `card: None` derivative.
    let bytes = crate::encode_snapshot_bytes(&state);
    let restored = crate::decode_snapshot_bytes(&bytes, &pack).expect("state snapshot");
    assert_eq!(restored, state);
    assert_eq!(
        restored
            .active_instance()
            .rules_history
            .facts
            .iter()
            .cloned()
            .collect::<Vec<_>>(),
        vec![fact]
    );
}

#[test]
fn a_view_carries_the_rules_history() {
    // Bolt's damage to a player is part of what each player sees.
    let pack = fixture_pack();
    let mountain = pack.id_for_oracle(MOUNTAIN).expect("mountain");
    let bolt = pack.id_for_oracle(BOLT).expect("bolt");
    let mut engine = MagicEngine::new_configured(
        MatchId([6; 16]),
        [21; 32],
        pack,
        [
            (PlayerId(1), vec![bolt, mountain]),
            (PlayerId(2), vec![mountain, mountain]),
        ],
        2,
        3,
    )
    .expect("engine");
    cast_bolt_at_second_player(&mut engine, mountain, bolt);
    let mut command_id = 3;
    for player in [PlayerId(1), PlayerId(2)] {
        commit_test_command(
            &mut engine,
            &mut command_id,
            player,
            MagicCommand::PassPriority,
        );
    }
    for viewer in [PlayerId(1), PlayerId(2)] {
        let view = engine.project(viewer);
        assert!(view.history.iter().any(|fact| matches!(
            fact.kind,
            vizier_magic::state::HistoryFactKind::Damage {
                recipient: vizier_magic::state::HistoryRecipient::Player(player),
                ..
            } if player == PlayerId(2)
        )));
        let decoded = crate::wire::decode_view(crate::wire::encode_view(&view, 1)).expect("view");
        assert_eq!(decoded.history, view.history);
    }
}
