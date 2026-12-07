use super::*;
use crate::state::{
    ContinuationId, ContinuationState, ExecutionState, FlowAddress, FlowStatus, GameInstanceId,
    GameInstanceState, StackChoices, SuspendedParent, TopologyDescriptor,
};
use vizier_core::ValidateDomain;

fn selected_child_state() -> EditableState {
    let mut state = new_state();
    let source = add_permanent(&mut state, PlayerId(1));
    let parent = state.scheduler.active;
    let game = GameInstanceId::from_index(u32::try_from(state.instances.len()).expect("game id"));
    let (mut child, child_flow) = GameInstanceState::new(
        game,
        &TopologyDescriptor::standard_two_player([PlayerId(1), PlayerId(2)], 20_i64.into()),
    )
    .expect("fresh child");
    child.parent = Some(SuspendedParent {
        game: parent.game,
        flow: parent.flow,
        continuation: ContinuationId(1),
    });
    child.flows.get_mut(child_flow).expect("child flow").status =
        FlowStatus::Runnable { ticket: 2 };
    assert_eq!(state.instances.insert(child).expect("child"), game);
    state
        .instances
        .get_mut(parent.game)
        .expect("parent")
        .flows
        .get_mut(parent.flow)
        .expect("parent flow")
        .status = FlowStatus::SuspendedBySubgame { child: game };
    let active = FlowAddress {
        game,
        flow: child_flow,
    };
    state.scheduler.active = active;
    state.scheduler.runnable = [active].into();
    state.scheduler.next_ticket = 3;
    state
        .instances
        .get_mut(parent.game)
        .expect("parent")
        .execution = ExecutionState::SuspendedBySubgame {
        flow: parent.flow,
        child: game,
        source: ObjectReference::Live(source),
        controller: PlayerId(1),
        result_players: vizier_content_magic::SubgameResultPlayers::Nonwinners,
        continuation: Box::new(ContinuationState {
            id: ContinuationId(1),
            program: ProgramId::from_index(0),
            instruction: 0,
            frames: Vec::new(),
            registers: vec![TypedValue::Integer(3_i64.into())],
            live_objects: Vec::new(),
            semantic_work: 7,
            choices: Some(StackChoices::default()),
        }),
    };
    state
        .domain()
        .validate()
        .expect("valid selected child graph");
    state
}

#[test]
fn selected_child_context_round_trips_without_replacing_root() {
    let state = selected_child_state();
    let restored = round_trip(&state);
    assert_eq!(restored, state);
    assert_eq!(
        restored.domain().active_flow_address(),
        state.scheduler.active
    );
    assert_eq!(restored.domain().root_instance().id, state.root_game);
    assert_eq!(restored.domain().header().root_game, state.root_game);
}

#[test]
fn a_retired_child_round_trips_but_cannot_keep_live_resources() {
    let mut state = selected_child_state();
    let child_id = state.scheduler.active.game;
    let event = state.next_event;
    let parent = state
        .instances
        .get(child_id)
        .unwrap()
        .parent
        .clone()
        .unwrap();
    let child = state.instances.get_mut(child_id).unwrap();
    child
        .players
        .get_mut(&PlayerId(1))
        .unwrap()
        .counters
        .insert(crate::state::CounterKindId(1), 17_i64.into());
    child.status = crate::state::GameInstanceStatus::Complete {
        event,
        outcomes: child
            .players
            .keys()
            .map(|player| crate::state::PlayerOutcome {
                player: *player,
                result: crate::state::WinLossDraw::Draw,
            })
            .collect(),
        reason: crate::state::EndReason::Concession,
    };
    let live = child.clone();
    let parent_game = state.instances.get_mut(parent.game).unwrap();
    parent_game.execution = ExecutionState::Ready;
    parent_game.flows.get_mut(parent.flow).unwrap().status = FlowStatus::Runnable { ticket: 3 };
    state.scheduler.active = FlowAddress {
        game: parent.game,
        flow: parent.flow,
    };
    state.scheduler.runnable = [state.scheduler.active].into();
    state.scheduler.next_ticket = 4;
    let mut domain = state.domain();
    crate::state::apply_committed_batch(
        &mut domain,
        &[crate::state::CommittedEvent {
            sequence: event,
            provenance: crate::state::EventProvenance {
                source: RulesSource::Rule(RuleTag(729)),
                cause: crate::state::CauseRef::Rule(RuleTag(729)),
                parent: None,
                transaction: state.next_transaction,
            },
            visibility: crate::state::VisibilityScope::Private,
            kind: crate::state::MagicEventKind::GameInstanceStatusChanged {
                game: child_id,
                before: live.status.clone(),
                after: crate::state::GameInstanceStatus::Retired { event },
            },
        }],
    )
    .unwrap();
    let state = EditableState(domain.serialization_record());
    assert!(state.instances.get(child_id).is_none());
    assert_eq!(round_trip(&state), state);
    let message =
        wire::MagicStateSnapshot::decode(encode_snapshot_bytes(&state).as_slice()).unwrap();
    assert_eq!(message.instances.len(), 1);
    assert_eq!(message.retired_instances.len(), 1);
    assert_eq!(
        message.retired_instances[0].id.as_ref().unwrap().value,
        child_id.index()
    );

    let mut missing_turn = message.clone();
    missing_turn.retired_instances[0].flows[0].last_turn = None;
    assert_eq!(
        decode_snapshot_bytes(&missing_turn.encode_to_vec())
            .unwrap_err()
            .kind,
        WireErrorKind::MissingField
    );
    let mut invalid_turn = message.clone();
    invalid_turn.retired_instances[0].flows[0]
        .last_turn
        .as_mut()
        .unwrap()
        .value = 0;
    assert_eq!(
        decode_snapshot_bytes(&invalid_turn.encode_to_vec())
            .unwrap_err()
            .kind,
        WireErrorKind::InvalidDomain
    );

    let mut invalid_scope = message.clone();
    let library = invalid_scope.retired_instances[0]
        .regions
        .iter_mut()
        .find(|region| region.kind == crate::wire::encode_zone(ZoneKind::Library))
        .unwrap();
    library.scope = Some(crate::wire::encode_region_scope(
        crate::state::RegionScope::Shared,
    ));
    assert_eq!(
        decode_snapshot_bytes(&invalid_scope.encode_to_vec())
            .unwrap_err()
            .kind,
        WireErrorKind::InvalidDomain
    );

    let mut duplicate = message.clone();
    duplicate
        .instances
        .push(crate::wire::state::encode_instance(&live));
    assert_eq!(
        decode_snapshot_bytes(&duplicate.encode_to_vec())
            .unwrap_err()
            .kind,
        WireErrorKind::DuplicateKey
    );

    let mut legacy = message;
    let mut invalid_live = live;
    invalid_live.status = crate::state::GameInstanceStatus::Retired { event };
    legacy.retired_instances.clear();
    legacy
        .instances
        .push(crate::wire::state::encode_instance(&invalid_live));
    assert_eq!(
        decode_snapshot_bytes(&legacy.encode_to_vec())
            .unwrap_err()
            .kind,
        WireErrorKind::InvalidDomain
    );
}

#[test]
fn subgame_checkpoint_requires_the_parent_continuation() {
    let state = selected_child_state();
    let mut message = wire::MagicStateSnapshot::decode(encode_snapshot_bytes(&state).as_slice())
        .expect("snapshot");
    let execution = message.instances[0]
        .execution
        .as_mut()
        .expect("parent execution");
    let wire::execution_state::Kind::Subgame(suspended) = execution.kind.as_mut().expect("kind")
    else {
        panic!("suspended subgame");
    };
    suspended.continuation = None;
    assert_eq!(
        decode_snapshot_bytes(&message.encode_to_vec())
            .expect_err("required parent continuation")
            .kind,
        WireErrorKind::MissingField
    );
}

#[test]
fn subgame_result_selection_is_hashed_and_required_in_checkpoints() {
    use vizier_content_magic::SubgameResultPlayers;
    let mut hashes = std::collections::BTreeSet::new();
    for selection in [
        SubgameResultPlayers::Nonwinners,
        SubgameResultPlayers::Winners,
        SubgameResultPlayers::Participants,
    ] {
        let mut state = selected_child_state();
        let root = state.root_game;
        let ExecutionState::SuspendedBySubgame { result_players, .. } =
            &mut state.instances.get_mut(root).unwrap().execution
        else {
            panic!("subgame continuation")
        };
        *result_players = selection;
        assert_eq!(round_trip(&state), state);
        hashes.insert(state.domain().canonical_hash());
    }
    assert_eq!(hashes.len(), 3);
    for invalid in [0, 4, -1] {
        let state = selected_child_state();
        let mut message =
            wire::MagicStateSnapshot::decode(encode_snapshot_bytes(&state).as_slice()).unwrap();
        let wire::execution_state::Kind::Subgame(suspended) = message.instances[0]
            .execution
            .as_mut()
            .unwrap()
            .kind
            .as_mut()
            .unwrap()
        else {
            panic!("subgame execution")
        };
        suspended.result_players = invalid;
        assert_eq!(
            decode_snapshot_bytes(&message.encode_to_vec())
                .expect_err("required typed result selection")
                .kind,
            WireErrorKind::UnknownTag
        );
    }
}

#[test]
fn scheduler_selection_is_required_and_prior_codecs_fail_closed() {
    let state = new_state();
    let mut message = wire::MagicStateSnapshot::decode(encode_snapshot_bytes(&state).as_slice())
        .expect("snapshot");
    message.scheduler.as_mut().expect("scheduler").active = None;
    assert_eq!(
        decode_snapshot_bytes(&message.encode_to_vec())
            .expect_err("missing active")
            .kind,
        WireErrorKind::MissingField
    );
    let mut message = wire::MagicStateSnapshot::decode(encode_snapshot_bytes(&state).as_slice())
        .expect("snapshot");
    message.header.as_mut().expect("header").event_codec_version =
        crate::state::MTG_EVENT_CODEC_VERSION.0 - 1;
    assert_eq!(
        decode_snapshot_bytes(&message.encode_to_vec())
            .expect_err("old event contract")
            .kind,
        WireErrorKind::UnsupportedVersion
    );
    let mut message = wire::MagicStateSnapshot::decode(encode_snapshot_bytes(&state).as_slice())
        .expect("snapshot");
    message.header.as_mut().expect("header").state_codec_version =
        crate::state::MTG_STATE_CODEC_VERSION.0 - 1;
    assert_eq!(
        decode_snapshot_bytes(&message.encode_to_vec())
            .expect_err("old state contract")
            .kind,
        WireErrorKind::UnsupportedVersion
    );
}
