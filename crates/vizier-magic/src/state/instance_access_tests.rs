use vizier_core::{
    CheckedI64, DecisionId, DeterministicRng, MatchId, ObjectId, PlayerId, ValidateDomain,
};

use super::{FlowAccessError, FlowAddress, GameInstanceId, MagicState, ObjectLocation, ZoneKind};
use crate::state::{
    ContinuationId, FlowId, FlowStatus, GameInstanceState, RegionContainerId, RegionContainerKind,
    RegionContainerState, RegionId, RegionOrder, RegionScope, SuspendedParent, TopologyDescriptor,
    VisibilityPolicy,
};
use crate::{CardPack, MagicEngine};

fn empty_state() -> MagicState {
    let match_id = MatchId([1; 16]);
    let rng = DeterministicRng::new(match_id, [2; 32], 0).snapshot();
    MagicState::new_two_player(match_id, [PlayerId(1), PlayerId(2)], rng).expect("two-player state")
}

fn root_address(state: &MagicState) -> FlowAddress {
    FlowAddress {
        game: state.root_game,
        flow: state.root_instance().flows.iter().next().expect("flow").0,
    }
}

// Structural fixtures exercise read scoping, not subgame creation or setup.
fn add_child(state: &mut MagicState, parent: FlowAddress) -> FlowAddress {
    let game = GameInstanceId::from_index(u32::try_from(state.instances.len()).expect("game id"));
    let (mut child, flow) = GameInstanceState::new(
        game,
        &TopologyDescriptor::standard_two_player([PlayerId(1), PlayerId(2)], CheckedI64::new(20)),
    )
    .expect("fresh child");
    child.parent = Some(SuspendedParent {
        game: parent.game,
        flow: parent.flow,
        continuation: ContinuationId(1),
    });
    child.flows.get_mut(flow).expect("flow").status = FlowStatus::Runnable { ticket: 2 };
    child.players.get_mut(&PlayerId(1)).expect("player").life = CheckedI64::new(7);
    assert_eq!(state.instances.insert(child).expect("child instance"), game);
    state
        .instances
        .get_mut(parent.game)
        .expect("parent")
        .flows
        .get_mut(parent.flow)
        .expect("parent flow")
        .status = FlowStatus::SuspendedBySubgame { child: game };
    let address = FlowAddress { game, flow };
    state.scheduler.active = address;
    state.scheduler.runnable = [address].into();
    state.scheduler.current = None;
    state.scheduler.next_ticket = 3;
    address
}

#[test]
fn flow_context_keeps_colliding_ids_local_and_preserves_root_identity() {
    let mut state = empty_state();
    let parent = root_address(&state);
    let child = add_child(&mut state, parent);
    let hash = state.canonical_hash();
    let record = state.serialization_record();
    let parent_view = state.flow_context(parent).expect("parent view");
    let child_view = state.flow_context(child).expect("child view");
    assert_eq!(parent.flow, child.flow);
    assert_eq!(
        parent_view.location(ZoneKind::Hand, Some(PlayerId(1))),
        child_view.location(ZoneKind::Hand, Some(PlayerId(1)))
    );
    assert_eq!(
        parent_view.instance().players[&PlayerId(1)].life,
        CheckedI64::new(20)
    );
    assert_eq!(
        child_view.instance().players[&PlayerId(1)].life,
        CheckedI64::new(7)
    );
    assert_eq!(child_view.address(), child);
    assert_eq!(
        state.active_flow_context().expect("active view").address(),
        child
    );
    assert_eq!(state.active_instance().id, child.game);
    assert!(matches!(
        parent_view.flow().status,
        FlowStatus::SuspendedBySubgame { .. }
    ));
    assert_eq!(state.root_instance().id, parent.game);
    assert_eq!(state.header().root_game, parent.game);
    assert_eq!(state.serialization_record(), record);
    assert_eq!(state.canonical_hash(), hash);
}

#[test]
fn flow_context_reads_waiting_child_without_a_runnable_flow() {
    let mut state = empty_state();
    let parent = root_address(&state);
    let child = add_child(&mut state, parent);
    let decision = DecisionId(9);
    state
        .instances
        .get_mut(child.game)
        .expect("child")
        .flows
        .get_mut(child.flow)
        .expect("flow")
        .status = FlowStatus::AwaitingDecision { decision };
    state.scheduler.runnable.clear();
    let view = state.active_flow_context().expect("waiting child");
    assert_eq!(
        view.flow().status,
        FlowStatus::AwaitingDecision { decision }
    );
    assert_eq!(view.instance().id, child.game);
    assert!(state.flow_context(parent).is_ok());
}

#[test]
fn scheduler_selection_rejects_missing_and_suspended_flows() {
    let mut state = empty_state();
    let parent = root_address(&state);
    let child = add_child(&mut state, parent);
    state.validate().expect("selected child graph");
    let hash = state.canonical_hash();
    state.scheduler.active = parent;
    assert_ne!(state.canonical_hash(), hash);
    assert!(state.validate().is_err());
    state.scheduler.active = FlowAddress {
        flow: FlowId::from_parts(child.flow.slot, child.flow.generation + 1),
        ..child
    };
    assert!(state.validate().is_err());
    state.scheduler.active = FlowAddress {
        game: GameInstanceId::from_index(99),
        ..child
    };
    assert!(state.validate().is_err());
}

#[test]
fn scheduler_selection_is_replayed_and_invalid_selection_rolls_back() {
    use crate::state::{
        CauseRef, CommittedEvent, EventProvenance, MagicEventKind, RuleTag, RulesSource,
        VisibilityScope, apply_committed_event,
    };
    let mut state = empty_state();
    let first = root_address(&state);
    let mut other = state
        .root_instance()
        .flows
        .get(first.flow)
        .expect("flow")
        .clone();
    let instance = state.instances.get_mut(first.game).expect("game");
    let mut stack = instance
        .regions
        .get(other.stack.region)
        .expect("stack")
        .clone();
    other.status = FlowStatus::Runnable { ticket: 2 };
    let flow = instance
        .flows
        .insert_with(|id| {
            other.id = id;
            other
        })
        .expect("flow");
    let region = instance
        .regions
        .insert_with(|id| {
            stack.id = id;
            stack.scope = RegionScope::Flow(flow);
            stack
        })
        .expect("stack");
    instance
        .flows
        .get_mut(flow)
        .expect("second flow")
        .stack
        .region = region;
    let second = FlowAddress { flow, ..first };
    state.scheduler.runnable.push_back(second);
    state.scheduler.next_ticket = 3;
    state.validate().expect("two runnable flows");
    let initial = state.clone();
    let before = state.scheduler.clone();
    let mut after = before.clone();
    after.active = second;
    let event = CommittedEvent {
        sequence: state.next_event,
        provenance: EventProvenance {
            source: RulesSource::Rule(RuleTag(729)),
            cause: CauseRef::Rule(RuleTag(729)),
            parent: None,
            transaction: state.next_transaction,
        },
        visibility: VisibilityScope::Public,
        kind: MagicEventKind::SchedulerChanged {
            before: before.clone(),
            after: after.clone(),
        },
    };
    apply_committed_event(&mut state, &event).expect("select second flow");
    assert_eq!(state.active_flow_address(), second);
    assert_eq!(state.root_instance().id, first.game);
    let mut replayed = initial.clone();
    apply_committed_event(&mut replayed, &event).expect("replay selection");
    assert_eq!(replayed, state);
    assert_eq!(replayed.canonical_hash(), state.canonical_hash());
    after.active.flow = FlowId::from_parts(99, 1);
    let invalid = CommittedEvent {
        kind: MagicEventKind::SchedulerChanged { before, after },
        ..event
    };
    let mut rejected = initial.clone();
    assert!(apply_committed_event(&mut rejected, &invalid).is_err());
    assert_eq!(rejected, initial);
}

#[test]
fn flow_context_rejects_missing_games_and_stale_flow_generations() {
    let mut state = empty_state();
    let address = root_address(&state);
    let missing_game = GameInstanceId::from_index(99);
    assert_eq!(
        state
            .flow_context(FlowAddress {
                game: missing_game,
                ..address
            })
            .unwrap_err(),
        FlowAccessError::MissingGame(missing_game)
    );
    let instance = state.instances.get_mut(address.game).expect("root");
    let mut previous = instance.flows.remove(address.flow).expect("removed flow");
    let replacement = instance
        .flows
        .insert_with(|id| {
            previous.id = id;
            previous
        })
        .expect("replacement");
    assert_eq!(replacement.slot, address.flow.slot);
    assert_ne!(replacement.generation, address.flow.generation);
    assert_eq!(
        state.flow_context(address).unwrap_err(),
        FlowAccessError::MissingFlow(address)
    );
    assert!(
        state
            .flow_context(FlowAddress {
                flow: replacement,
                ..address
            })
            .is_ok()
    );
    let missing = FlowAddress {
        flow: FlowId::from_parts(99, 1),
        ..address
    };
    assert_eq!(
        state.flow_context(missing).unwrap_err(),
        FlowAccessError::MissingFlow(missing)
    );
}

#[test]
fn flow_context_uses_its_stack_and_rejects_another_flows_stack() {
    let mut state = empty_state();
    let first = root_address(&state);
    let instance = state.instances.get_mut(first.game).expect("root");
    let mut flow = instance.flows.get(first.flow).expect("flow").clone();
    let mut stack = instance
        .regions
        .get(flow.stack.region)
        .expect("stack")
        .clone();
    let second_flow = instance
        .flows
        .insert_with(|id| {
            flow.id = id;
            flow
        })
        .expect("second flow");
    let second_stack = instance
        .regions
        .insert_with(|id| {
            stack.id = id;
            stack.scope = RegionScope::Flow(second_flow);
            stack
        })
        .expect("second stack");
    instance
        .flows
        .get_mut(second_flow)
        .expect("second flow")
        .stack
        .region = second_stack;
    let first_view = state.flow_context(first).expect("first");
    let second_view = state
        .flow_context(FlowAddress {
            flow: second_flow,
            ..first
        })
        .expect("second");
    let first_location = first_view
        .location(ZoneKind::Stack, None)
        .expect("first stack");
    let second_location = second_view
        .location(ZoneKind::Stack, None)
        .expect("second stack");
    assert_ne!(first_location, second_location);
    assert_eq!(second_location.region, second_stack);
    assert_eq!(first_view.objects_in(second_location), None);
    assert_eq!(second_view.objects_in(first_location), None);
    assert_eq!(second_view.objects_in(second_location), Some(&[][..]));
}

#[test]
fn flow_context_checks_region_container_generations_and_player_scopes() {
    let mut state = empty_state();
    let address = root_address(&state);
    let command = state
        .flow_context(address)
        .expect("view")
        .location(ZoneKind::Command, None)
        .expect("command zone");
    let region = state
        .instances
        .get_mut(address.game)
        .expect("root")
        .regions
        .get_mut(command.region)
        .expect("command region");
    let container = region
        .containers
        .insert_with(|id| RegionContainerState {
            id,
            kind: RegionContainerKind::PlanarDeck,
            order: RegionOrder::TopAtEnd,
            visibility: VisibilityPolicy::Hidden,
            objects: Vec::new(),
            identity_epoch: 0,
        })
        .expect("container");
    let view = state.flow_context(address).expect("view");
    assert_eq!(
        view.objects_in(ObjectLocation {
            container: Some(container),
            ..command
        }),
        Some(&[][..])
    );
    assert_eq!(
        view.objects_in(ObjectLocation {
            container: Some(RegionContainerId::from_parts(
                container.slot,
                container.generation + 1
            )),
            ..command
        }),
        None
    );
    assert_eq!(
        view.objects_in(ObjectLocation {
            region: RegionId::from_index(99),
            container: None
        }),
        None
    );
    assert_eq!(view.location(ZoneKind::Hand, Some(PlayerId(99))), None);
    assert_eq!(view.location(ZoneKind::Hand, None), None);
    assert_eq!(
        view.location(ZoneKind::Battlefield, Some(PlayerId(1))),
        None
    );
}

#[test]
fn flow_context_scopes_global_objects_and_region_membership_to_the_child() {
    let pack = CardPack::from_json_lines(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/cards/vertical-slice.jsonl"
    )))
    .expect("pack");
    let land = pack
        .id_for_oracle("a3fb7228-e76b-4e96-a40e-20b5fed75685")
        .expect("land");
    let mut state = MagicEngine::new(
        MatchId([3; 16]),
        [4; 32],
        pack.clone(),
        [(PlayerId(1), vec![land]), (PlayerId(2), vec![land])],
    )
    .expect("engine")
    .state;
    let parent = root_address(&state);
    let child = add_child(&mut state, parent);
    let objects: Vec<_> = state.objects().iter().map(|(id, _)| id).collect();
    let child_library = state
        .flow_context(child)
        .expect("child")
        .location(ZoneKind::Library, Some(PlayerId(1)))
        .expect("library");
    let transfer = crate::state::propose_zone_changes(
        &state,
        &crate::state::ZoneChangeContext {
            catalog: pack.catalog(),
            characteristic_rules: &crate::state::CharacteristicRules::default(),
        },
        &[crate::state::ZoneChangeRequest::move_to(
            objects[0],
            child.game,
            child_library,
            crate::state::RegionPlacement::Top,
            crate::state::ObjectRole::ZoneCard,
        )],
    )
    .expect("scoped fixture transfer");
    let moved = transfer.transitions[0].successors[0].object.id;
    crate::state::apply_zone_change_batch_in_event(&mut state, &transfer).expect("fixture move");
    let parent_view = state.flow_context(parent).expect("parent");
    let child_view = state.flow_context(child).expect("child");
    assert!(child_view.object(moved).is_some());
    assert!(child_view.object(objects[0]).is_none());
    assert!(parent_view.object(objects[0]).is_none());
    assert!(child_view.object(objects[1]).is_none());
    assert!(parent_view.object(objects[1]).is_some());
    assert_eq!(child_view.objects_in(child_library), Some(&[moved][..]));
    assert!(
        !parent_view
            .objects_in(child_library)
            .expect("parent location")
            .contains(&moved)
    );
    assert!(child_view.object(ObjectId::from_parts(99, 1)).is_none());
}
