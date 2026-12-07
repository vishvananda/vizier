use super::*;
use vizier_engine::ids::{RegionContainerId, RegionId};
use vizier_engine::transition::{placement_index, propose_zone_changes};

#[path = "transition_hook_tests.rs"]
mod hooks;

fn location(index: u32) -> ObjectLocation {
    ObjectLocation {
        region: RegionId::from_index(index),
        container: None,
    }
}

fn fixture(order: RegionOrder) -> (ReferenceZoneState, Vec<ReferenceRequest>) {
    let game = GameInstanceId::from_index(0);
    let objects = (0..3)
        .map(|slot| ObjectId::from_parts(slot, 1))
        .collect::<Vec<_>>();
    let state = ReferenceZoneState {
        objects: objects
            .iter()
            .map(|object| {
                (
                    *object,
                    TransitionObject {
                        object: *object,
                        game,
                        location: location(0),
                    },
                )
            })
            .collect(),
        regions: BTreeMap::from([
            ((game, location(0)), (order, objects.clone())),
            ((game, location(1)), (order, Vec::new())),
        ]),
        last_known_count: 7,
    };
    let requests = objects[..2]
        .iter()
        .map(|object| ReferenceRequest {
            object: *object,
            destination: Some((game, location(1), RegionPlacement::Top)),
        })
        .collect();
    (state, requests)
}

#[test]
fn reference_moves_meet_the_shared_contract_without_mutating_state() {
    crate::incarnation::immediate_successor_rejects_later_and_ambiguous_incarnations();
    crate::destruction::replacements_join_the_original_batch_without_duplicate_destruction();
    crate::destruction::unresolved_choices_return_no_partial_plan();
    crate::query_distinct::qualified_values_are_distinct_and_failures_are_preserved();
    crate::creation_attachment::check_creation_precedes_attachment();
    crate::creation_batch::reservations_distinguish_simultaneous_creations_and_refuse_capacity();
    crate::creation_batch::failing_creation_cannot_publish_a_partial_batch();
    crate::creation_batch::delayed_followup_retains_exact_creation_batch_and_is_atomic();
    crate::temporary_move::source_bound_move_is_atomic_and_incarnation_gated();
    let (state, requests) = fixture(RegionOrder::TopAtEnd);
    let before = state.clone();
    crate::transition::check_zone_change_contract(&state, &(), &requests);
    let plan = propose_zone_changes(&state, &(), &requests).unwrap();
    for (index, transition) in plan.transitions.iter().enumerate() {
        assert_eq!(transition.before, state.objects[&requests[index].object]);
        assert_eq!(
            transition.last_known,
            LastKnownId::from_index(7 + u32::try_from(index).unwrap())
        );
        assert_eq!(
            transition.successors[0].object.object,
            successor_id(requests[index].object).unwrap()
        );
        assert_eq!(
            transition.successors[0].position.index,
            u32::try_from(index).unwrap()
        );
    }
    assert_eq!(state, before);
}

#[test]
fn departures_are_removed_together_before_same_region_insertions() {
    let (state, mut requests) = fixture(RegionOrder::TopAtEnd);
    let game = GameInstanceId::from_index(0);
    for request in &mut requests {
        request.destination = Some((game, location(0), RegionPlacement::Top));
    }
    let plan = propose_zone_changes(&state, &(), &requests).unwrap();
    assert_eq!(plan.transitions[0].successors[0].position.index, 1);
    assert_eq!(plan.transitions[1].successors[0].position.index, 2);

    // Retirement participates in the same removal pass but has no successor.
    requests[1].destination = None;
    let plan = propose_zone_changes(&state, &(), &requests).unwrap();
    assert_eq!(plan.transitions[0].successors[0].position.index, 1);
    assert!(plan.transitions[1].successors.is_empty());
}

#[test]
fn insertion_order_covers_every_region_order_and_edge() {
    for (order, top, bottom) in [
        (RegionOrder::TopAtStart, 0, 3),
        (RegionOrder::TopAtEnd, 3, 0),
        (RegionOrder::Cyclic, 0, 3),
        (RegionOrder::Unordered, 3, 3),
    ] {
        assert_eq!(placement_index(order, RegionPlacement::Top, 3), Ok(top));
        assert_eq!(
            placement_index(order, RegionPlacement::Bottom, 3),
            Ok(bottom)
        );
        assert_eq!(placement_index(order, RegionPlacement::Top, 0), Ok(0));
        assert_eq!(placement_index(order, RegionPlacement::Bottom, 0), Ok(0));
        assert_eq!(
            placement_index(order, RegionPlacement::Position(3), 3),
            Ok(3)
        );
        assert_eq!(
            placement_index(order, RegionPlacement::Position(4), 3),
            Err(ZoneChangeFailure::InvalidPlacement)
        );
        let (state, requests) = fixture(order);
        let plan = propose_zone_changes(&state, &(), &requests).unwrap();
        let expected = u32::from(matches!(
            order,
            RegionOrder::TopAtEnd | RegionOrder::Unordered
        ));
        assert_eq!(plan.transitions[0].successors[0].position.index, 0);
        assert_eq!(plan.transitions[1].successors[0].position.index, expected);
    }
}

#[test]
fn source_and_destination_locations_are_scoped_by_game_and_container() {
    let (mut state, mut requests) = fixture(RegionOrder::TopAtEnd);
    let source_game = GameInstanceId::from_index(0);
    let destination_game = GameInstanceId::from_index(1);
    let container = ObjectLocation {
        region: location(0).region,
        container: Some(RegionContainerId::from_parts(0, 1)),
    };
    state.regions.insert(
        (destination_game, location(0)),
        (RegionOrder::TopAtEnd, Vec::new()),
    );
    state.regions.insert(
        (source_game, container),
        (RegionOrder::TopAtEnd, Vec::new()),
    );
    requests[0].destination = Some((destination_game, location(0), RegionPlacement::Top));
    requests[1].destination = Some((source_game, container, RegionPlacement::Top));
    let plan = propose_zone_changes(&state, &(), &requests).unwrap();
    assert_eq!(plan.game, source_game);
    for transition in &plan.transitions {
        assert_eq!(transition.successors[0].position.index, 0);
    }
    assert_eq!(
        plan.transitions[1].successors[0].position.location,
        container
    );
    // A later departure from that container must not read the loose membership.
    let object = requests[1].object;
    state.objects.get_mut(&object).unwrap().location = container;
    state
        .regions
        .get_mut(&(source_game, location(0)))
        .unwrap()
        .1
        .retain(|id| *id != object);
    state
        .regions
        .get_mut(&(source_game, container))
        .unwrap()
        .1
        .push(object);
    requests[1].destination = Some((source_game, location(1), RegionPlacement::Top));
    assert!(propose_zone_changes(&state, &(), &requests).is_ok());
}

#[test]
fn invalid_sources_fail_before_planning() {
    let (mut state, mut requests) = fixture(RegionOrder::TopAtEnd);
    requests[1].object = ObjectId::from_parts(1, 2);
    assert_eq!(
        propose_zone_changes(&state, &(), &requests),
        Err(ZoneChangeFailure::UnknownObject)
    );
    requests[1].object = ObjectId::from_parts(1, 1);
    state.objects.get_mut(&requests[1].object).unwrap().game = GameInstanceId::from_index(1);
    assert_eq!(
        propose_zone_changes(&state, &(), &requests),
        Err(ZoneChangeFailure::CrossGameBatch)
    );
}

#[test]
fn invalid_memberships_and_late_placement_failure_leave_state_intact() {
    let (mut state, mut requests) = fixture(RegionOrder::TopAtEnd);
    let game = GameInstanceId::from_index(0);
    // The first successor has already been planned when the second fails.
    requests[1].destination = Some((game, location(1), RegionPlacement::Position(2)));
    let before = state.clone();
    assert_eq!(
        propose_zone_changes(&state, &(), &requests),
        Err(ZoneChangeFailure::InvalidPlacement)
    );
    assert_eq!(state, before);
    requests[1].destination = Some((game, location(9), RegionPlacement::Top));
    assert_eq!(
        propose_zone_changes(&state, &(), &requests),
        Err(ZoneChangeFailure::UnknownRegion)
    );
    requests[1].destination = None;
    state
        .regions
        .get_mut(&(game, location(0)))
        .unwrap()
        .1
        .remove(0);
    assert_eq!(
        propose_zone_changes(&state, &(), &requests),
        Err(ZoneChangeFailure::MissingRegionMembership)
    );
}

#[test]
fn snapshot_and_successor_id_exhaustion_never_wrap() {
    let (mut state, requests) = fixture(RegionOrder::TopAtEnd);
    state.last_known_count = u32::MAX as usize;
    let plan = propose_zone_changes(&state, &(), &requests[..1]).unwrap();
    assert_eq!(
        plan.transitions[0].last_known,
        LastKnownId::from_index(u32::MAX)
    );
    assert_eq!(
        propose_zone_changes(&state, &(), &requests),
        Err(ZoneChangeFailure::IdentityExhausted)
    );
    assert_eq!(
        successor_id(ObjectId::from_parts(5, u32::MAX)),
        Err(ZoneChangeFailure::IdentityExhausted)
    );
    assert_eq!(
        successor_id(ObjectId::from_parts(5, 8)),
        Ok(ObjectId::from_parts(5, 9))
    );
}
