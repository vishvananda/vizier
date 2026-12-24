use vizier_core::{EventSeq, PlayerId, ValidateDomain};

use super::*;

#[path = "game_entity_store_tests.rs"]
mod entity_storage;

fn child_events(state: &MagicState) -> (Vec<CommittedEvent>, FlowAddress) {
    let parent = state.scheduler.active;
    let game = GameInstanceId::from_index(u32::try_from(state.instances.len()).expect("game"));
    let (mut child, flow) = GameInstanceState::new(
        game,
        &TopologyDescriptor::standard_two_player([PlayerId(1), PlayerId(2)], 20_i64.into()),
    )
    .expect("fresh child");
    let continuation = ContinuationId(state.next_transaction.0);
    child.parent = Some(SuspendedParent {
        game: parent.game,
        flow: parent.flow,
        continuation,
    });
    child.flows.get_mut(flow).expect("child flow").status = FlowStatus::Runnable { ticket: 2 };
    let address = FlowAddress { game, flow };
    let source = state.active_objects().next().expect("parent source").0;
    let suspended = ExecutionState::SuspendedBySubgame {
        flow: parent.flow,
        child: game,
        source: ObjectReference::Live(source),
        controller: PlayerId(1),
        result_players: vizier_content_magic::SubgameResultPlayers::Nonwinners,
        continuation: Box::new(ContinuationState {
            id: continuation,
            program: vizier_content_magic::ProgramId::from_index(0),
            instruction: 0,
            frames: Vec::new(),
            registers: vec![TypedValue::Player(PlayerId(1))],
            live_objects: Vec::new(),
            semantic_work: 1,
            choices: Some(StackChoices::default()),
        }),
    };
    let mut scheduler = state.scheduler.clone();
    scheduler.active = address;
    scheduler.current = None;
    scheduler.runnable = [address].into();
    scheduler.next_ticket = 3;
    let kinds = vec![
        MagicEventKind::ExecutionChanged {
            game: parent.game,
            before: Box::new(state.active_instance().execution.clone()),
            after: Box::new(suspended),
        },
        MagicEventKind::FlowStatusChanged {
            game: parent.game,
            flow: parent.flow,
            before: state
                .active_instance()
                .flows
                .get(parent.flow)
                .expect("parent flow")
                .status
                .clone(),
            after: FlowStatus::SuspendedBySubgame { child: game },
        },
        MagicEventKind::GameInstanceCreated(Box::new(child)),
        MagicEventKind::SchedulerChanged {
            before: state.scheduler.clone(),
            after: scheduler,
        },
    ];
    (events(state, kinds), address)
}

fn events(state: &MagicState, kinds: Vec<MagicEventKind>) -> Vec<CommittedEvent> {
    kinds
        .into_iter()
        .enumerate()
        .map(|(offset, kind)| CommittedEvent {
            sequence: EventSeq(state.next_event.0 + u64::try_from(offset).expect("event offset")),
            provenance: EventProvenance {
                source: RulesSource::Rule(RuleTag(729)),
                cause: CauseRef::Rule(RuleTag(729)),
                parent: None,
                transaction: state.next_transaction,
            },
            visibility: VisibilityScope::Private,
            kind,
        })
        .collect()
}

fn retirement_events(state: &MagicState) -> Vec<CommittedEvent> {
    let child = state.active_instance();
    let parent = child.parent.as_ref().unwrap();
    let parent_game = state.instances.get(parent.game).unwrap();
    let mut scheduler = state.scheduler.clone();
    scheduler.active = FlowAddress {
        game: parent.game,
        flow: parent.flow,
    };
    scheduler.runnable = [scheduler.active].into();
    scheduler.current = None;
    scheduler.next_ticket += 1;
    events(
        state,
        vec![
            MagicEventKind::GameInstanceStatusChanged {
                game: child.id,
                before: child.status.clone(),
                after: GameInstanceStatus::Retired {
                    event: state.next_event,
                },
            },
            MagicEventKind::ExecutionChanged {
                game: parent.game,
                before: Box::new(parent_game.execution.clone()),
                after: Box::new(ExecutionState::Ready),
            },
            MagicEventKind::FlowStatusChanged {
                game: parent.game,
                flow: parent.flow,
                before: parent_game.flows.get(parent.flow).unwrap().status.clone(),
                after: FlowStatus::Runnable {
                    ticket: state.scheduler.next_ticket,
                },
            },
            MagicEventKind::SchedulerChanged {
                before: state.scheduler.clone(),
                after: scheduler,
            },
        ],
    )
}

#[test]
fn child_retirement_clears_resources_and_rolls_back_with_parent_resumption() {
    let (mut state, _) = super::event_tests::state_with_damage_sources();
    let (begin, child) = child_events(&state);
    apply_committed_batch(&mut state, &begin).unwrap();
    let game = state.instances.get_mut(child.game).unwrap();
    game.players
        .get_mut(&PlayerId(1))
        .unwrap()
        .counters
        .insert(CounterKindId(7), 4_i64.into());
    let complete = events(
        &state,
        vec![MagicEventKind::GameInstanceStatusChanged {
            game: child.game,
            before: GameInstanceStatus::Running,
            after: GameInstanceStatus::Complete {
                event: state.next_event,
                outcomes: vec![
                    PlayerOutcome {
                        player: PlayerId(1),
                        result: WinLossDraw::Loss,
                    },
                    PlayerOutcome {
                        player: PlayerId(2),
                        result: WinLossDraw::Win,
                    },
                ],
                reason: EndReason::Concession,
            },
        }],
    );
    apply_committed_batch(&mut state, &complete).unwrap();
    let initial = state.clone();
    let retired = retirement_events(&state);
    let mut invalid = retired.clone();
    invalid.push(CommittedEvent {
        sequence: EventSeq(retired.last().unwrap().sequence.0 + 1),
        provenance: retired[0].provenance.clone(),
        visibility: VisibilityScope::Public,
        kind: MagicEventKind::LifeChanged {
            game: state.root_game,
            player: PlayerId(1),
            before: 987_i64.into(),
            after: 0_i64.into(),
        },
    });
    assert!(apply_committed_batch(&mut state, &invalid).is_err());
    assert_eq!(
        state, initial,
        "rollback restores the retired child's complete resource state"
    );
    let mut incremental = IncrementalStateHash::from_state(&state);
    apply_committed_batch(&mut state, &retired).unwrap();
    incremental.refresh_after_batch(&state, &retired);
    assert_eq!(incremental.root(), state.canonical_hash());
    assert_eq!(state.active_game_id(), state.root_game);
    assert!(matches!(
        state.instances.record(child.game).unwrap().status(),
        GameInstanceStatus::Retired { .. }
    ));
    assert!(state.instances.get(child.game).is_none());
    assert!(state.instances.get_mut(child.game).is_none());
    assert!(state.flow_context(child).is_err());
    for (player, turn, valid) in [(1, 1, true), (1, 2, false), (99, 1, false)] {
        let duration = Duration::UntilNextTurn {
            game: child.game,
            flow: child.flow,
            player: PlayerId(player),
            created_during: TurnId(turn),
        };
        assert_eq!(
            super::validate::validate_duration(&state, child.game, &duration).is_ok(),
            valid,
            "history validates turn bounds and membership without providing a live flow"
        );
    }
    let mut replay = initial;
    apply_committed_batch(&mut replay, &retired).unwrap();
    assert_eq!(replay, state);
    let repeated = events(&replay, vec![retired[0].kind.clone()]);
    assert!(apply_committed_batch(&mut replay, &repeated).is_err());
    assert_eq!(replay, state);
}

#[test]
fn subgame_creation_replays_with_an_independent_parent_continuation() {
    let (initial, _) = super::event_tests::state_with_damage_sources();
    let (begin, child) = child_events(&initial);
    let mut live = initial.clone();
    let mut replay = initial.clone();
    let mut incremental = IncrementalStateHash::from_state(&initial);
    apply_committed_batch(&mut live, &begin).expect("start child");
    for record in live.instances.records().values() {
        let GameInstanceRecord::Live(game) = record else {
            panic!("both instances are live");
        };
        let mut prior = vizier_core::CanonicalHasher::new(b"live-instance-storage-proof");
        let mut current = vizier_core::CanonicalHasher::new(b"live-instance-storage-proof");
        super::hash::hash_instance(&mut prior, game.state());
        super::hash::hash_instance_record(&mut current, record);
        assert_eq!(prior.finish(), current.finish());
    }
    incremental.refresh_after_batch(&live, &begin);
    assert_eq!(incremental.root(), live.canonical_hash());
    apply_committed_batch(&mut replay, &begin).expect("replay child");
    assert_eq!(live, replay);
    assert_eq!(live.active_flow_address(), child);
    assert_eq!(live.root_game, initial.root_game);
    assert_eq!(
        live.root_instance().players,
        initial.root_instance().players
    );
    let suspended = live.root_instance().execution.clone();
    let child_command = events(
        &live,
        vec![MagicEventKind::LifeChanged {
            game: child.game,
            player: PlayerId(1),
            before: 20_i64.into(),
            after: 17_i64.into(),
        }],
    );
    apply_committed_batch(&mut live, &child_command).expect("independent child command");
    incremental.refresh_after_batch(&live, &child_command);
    assert_eq!(incremental.root(), live.canonical_hash());
    apply_committed_batch(&mut replay, &child_command).expect("child command replay");
    assert_eq!(live, replay);
    assert_eq!(live.root_instance().execution, suspended);
    live.validate()
        .expect("parent continuation survives newer child revision");
    let restored = MagicState::from_serialization_record(live.serialization_record());
    restored.validate().expect("restored graph");
    assert_eq!(restored.canonical_hash(), live.canonical_hash());
}

#[test]
fn a_failed_subgame_start_rolls_back_only_its_uncommitted_instance() {
    let (initial, _) = super::event_tests::state_with_damage_sources();
    let (mut begin, _) = child_events(&initial);
    let MagicEventKind::SchedulerChanged { after, .. } =
        &mut begin.last_mut().expect("scheduler").kind
    else {
        panic!("scheduler event");
    };
    after.active = initial.scheduler.active;
    let mut state = initial.clone();
    assert!(apply_committed_batch(&mut state, &begin).is_err());
    assert_eq!(state, initial);
    let (begin, child) = child_events(&state);
    apply_committed_batch(&mut state, &begin).expect("retry after rollback");
    assert_eq!(state.instances.len(), 2);
    assert_eq!(state.active_flow_address(), child);
}

#[test]
fn child_completion_keeps_match_and_parent_running() {
    let (mut state, _) = super::event_tests::state_with_damage_sources();
    let (begin, child) = child_events(&state);
    apply_committed_batch(&mut state, &begin).expect("child");
    let parent = state.root_instance().clone();
    let mut incremental = IncrementalStateHash::from_state(&state);
    let end = MagicEventKind::GameInstanceStatusChanged {
        game: child.game,
        before: GameInstanceStatus::Running,
        after: GameInstanceStatus::Complete {
            event: state.next_event,
            outcomes: vec![
                PlayerOutcome {
                    player: PlayerId(1),
                    result: WinLossDraw::Loss,
                },
                PlayerOutcome {
                    player: PlayerId(2),
                    result: WinLossDraw::Win,
                },
            ],
            reason: EndReason::Concession,
        },
    };
    let ending = events(&state, vec![end]);
    apply_committed_batch(&mut state, &ending).expect("complete child");
    incremental.refresh_after_batch(&state, &ending);
    assert_eq!(incremental.root(), state.canonical_hash());
    assert_eq!(state.status(), &MatchStatus::InProgress);
    assert_eq!(state.root_instance(), &parent);
    assert!(matches!(
        state.active_instance().status,
        GameInstanceStatus::Complete { .. }
    ));
    let mut repeated = ending;
    repeated[0].sequence = state.next_event;
    repeated[0].provenance.transaction = state.next_transaction;
    let before = state.clone();
    assert!(apply_committed_batch(&mut state, &repeated).is_err());
    assert_eq!(state, before);
}

#[test]
fn subgame_continuation_rejects_a_wrong_parent_link() {
    let (mut state, _) = super::event_tests::state_with_damage_sources();
    let (mut begin, _) = child_events(&state);
    let MagicEventKind::ExecutionChanged { after, .. } = &mut begin[0].kind else {
        panic!("subgame execution")
    };
    let ExecutionState::SuspendedBySubgame { continuation, .. } = after.as_mut() else {
        panic!("subgame suspension")
    };
    continuation.id = ContinuationId(0);
    let before = state.clone();
    assert!(apply_committed_batch(&mut state, &begin).is_err());
    assert_eq!(state, before);
}

#[test]
fn parent_continuation_survives_its_source_moving_into_the_child() {
    let (mut state, sources) = super::event_tests::state_with_damage_sources();
    let old = sources[0];
    let pack = crate::CardPack::from_json_lines(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/cards/vertical-slice.jsonl"
    )))
    .expect("pack");
    let (begin, child) = child_events(&state);
    apply_committed_batch(&mut state, &begin).expect("child");
    let root = state.root_game;
    let ExecutionState::SuspendedBySubgame { continuation, .. } =
        &mut state.instances.get_mut(root).expect("parent").execution
    else {
        panic!("suspended")
    };
    continuation
        .registers
        .push(TypedValue::Object(ObjectReference::Live(old)));
    continuation.live_objects.push(old);
    continuation
        .choices
        .as_mut()
        .expect("choices")
        .ordered_objects
        .push(ObjectReference::Live(old));
    state.validate().expect("source captures");
    let initial = state.clone();
    let destination = state
        .active_flow_context()
        .expect("child context")
        .location(ZoneKind::Hand, Some(PlayerId(1)))
        .expect("child hand");
    let movement = propose_zone_changes(
        &state,
        &ZoneChangeContext {
            catalog: pack.catalog(),
            characteristic_rules: &CharacteristicRules::default(),
        },
        &[ZoneChangeRequest::move_to(
            old,
            child.game,
            destination,
            RegionPlacement::Top,
            ObjectRole::ZoneCard,
        )],
    )
    .expect("cross-game card transfer");
    let last_known = movement.transitions[0].last_known.id;
    let successor = movement.transitions[0].successors[0].object.id;
    let transfer = events(&state, vec![MagicEventKind::ZoneChanged(movement)]);
    apply_committed_batch(&mut state, &transfer).expect("parent departure");
    let mut replay = initial;
    apply_committed_batch(&mut replay, &transfer).expect("replay parent departure");
    assert_eq!(state, replay);
    assert_eq!(
        state.objects().get(successor).expect("child card").game,
        child.game
    );
    let ExecutionState::SuspendedBySubgame {
        source,
        continuation,
        ..
    } = &state.root_instance().execution
    else {
        panic!("suspended resolution")
    };
    assert_eq!(source, &ObjectReference::LastKnown(last_known));
    assert_eq!(
        continuation.registers.last(),
        Some(&TypedValue::Object(ObjectReference::LastKnown(last_known)))
    );
    assert_eq!(
        continuation
            .choices
            .as_ref()
            .expect("choices")
            .ordered_objects,
        vec![ObjectReference::LastKnown(last_known)]
    );
    assert!(continuation.live_objects.is_empty());
    state
        .validate()
        .expect("suspended source no longer physically in parent");
}
