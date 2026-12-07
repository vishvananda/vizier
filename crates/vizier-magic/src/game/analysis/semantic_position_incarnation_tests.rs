use super::*;
use crate::game::analysis::semantic_incarnations::Incarnations;
use crate::state::{LastKnownId, ObjectReference, VisibilityPolicy};
use crate::{SemanticIncarnation, SemanticPastIncarnationHandle, ViewerProjection};

fn capture(engine: &mut MagicEngine, object: ObjectId) -> LastKnownId {
    let id = LastKnownId::from_index(u32::try_from(engine.state.last_known.len()).unwrap());
    let snapshot = crate::state::capture_object_information(
        &engine.state,
        engine.pack.catalog(),
        &engine.characteristic_rules,
        engine.rules_query().object(object).unwrap(),
        engine.state.next_event,
        id,
    )
    .unwrap();
    commit(
        engine,
        MagicEventKind::ObjectInformationCaptured(Box::new(snapshot)),
    );
    id
}

fn context(engine: &MagicEngine, viewer: PlayerId) -> Context {
    Context::semantic_seed(engine, &BTreeMap::new(), viewer)
        .unwrap()
        .0
}

fn depart(engine: &mut MagicEngine, objects: &[ObjectId]) {
    let requests = objects
        .iter()
        .map(|object| {
            ZoneChangeRequest::move_to(
                *object,
                engine.state.active_game_id(),
                engine.location(ZoneKind::Hand, Some(PlayerId(1))),
                RegionPlacement::Top,
                ObjectRole::ZoneCard,
            )
        })
        .collect::<Vec<_>>();
    let batch = engine.zone_batch(&requests).unwrap();
    commit(engine, MagicEventKind::ZoneChanged(batch));
}

#[test]
fn semantic_incarnations_keep_distinct_captures_of_one_public_object_together() {
    let original = super::references::initial_with_growth(false, false);
    let before = original.position.engine.serialization_record();
    let mut engine = (*original.position.engine).clone();
    let object = *engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .find(|object| {
            engine.card_definition(**object) == engine.pack.id_for_name("Prodigal Sorcerer")
        })
        .unwrap();
    let first = capture(&mut engine, object);
    let ObjectRole::Permanent(permanent) = &engine.rules_query().object(object).unwrap().role
    else {
        panic!("permanent");
    };
    let before_tap = permanent.clone();
    let mut after_tap = before_tap.clone();
    after_tap.set_tapped(true, engine.state.next_timestamp);
    commit(
        &mut engine,
        MagicEventKind::PermanentChanged {
            object,
            before: before_tap,
            after: after_tap,
            tapped_by: None,
        },
    );
    let second = capture(&mut engine, object);
    assert_ne!(first, second);
    assert_ne!(
        engine.rules_query().last_known(first).unwrap().object.role,
        engine.rules_query().last_known(second).unwrap().object.role
    );
    for viewer in [PlayerId(1), PlayerId(2)] {
        let context = context(&engine, viewer);
        let expected = SemanticIncarnation::Present(context.bound_object(object).unwrap());
        let mut bindings = Incarnations::default();
        assert_eq!(bindings.bind(&engine, &context, first).unwrap(), expected);
        assert_eq!(bindings.bind(&engine, &context, second).unwrap(), expected);
    }
    depart(&mut engine, &[object]);
    for viewer in [PlayerId(1), PlayerId(2)] {
        let context = context(&engine, viewer);
        let mut bindings = Incarnations::default();
        let expected = SemanticIncarnation::Departed(SemanticPastIncarnationHandle(1));
        assert_eq!(bindings.bind(&engine, &context, second).unwrap(), expected);
        assert_eq!(bindings.bind(&engine, &context, first).unwrap(), expected);
    }
    assert_eq!(
        crate::state::object_information::incarnation(
            &engine.state,
            &ObjectReference::LastKnown(first)
        ),
        crate::state::object_information::incarnation(
            &engine.state,
            &ObjectReference::LastKnown(second)
        )
    );
    vizier_core::ValidateDomain::validate(&engine.state).unwrap();
    crate::state::validate_pinned_content(&engine.state, &engine.pack).unwrap();
    assert_eq!(original.position.engine.serialization_record(), before);
}

#[test]
fn semantic_incarnations_do_not_merge_distinct_identical_public_cards() {
    let original = super::references::initial_with_growth(false, false);
    let mut engine = (*original.position.engine).clone();
    let islands = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .filter(|object| {
            engine.card_definition(*object) == engine.pack.id_for_name("Island")
                && engine.owner(*object) == Some(PlayerId(1))
        })
        .take(2)
        .collect::<Vec<_>>();
    assert_eq!(islands.len(), 2);
    let first = capture(&mut engine, islands[0]);
    let second = capture(&mut engine, islands[1]);
    depart(&mut engine, &islands);
    let context = context(&engine, PlayerId(1));
    let mut bindings = Incarnations::default();
    let a = bindings.bind(&engine, &context, second).unwrap();
    let b = bindings.bind(&engine, &context, first).unwrap();
    assert_ne!(a, b);
    assert_eq!(
        a,
        SemanticIncarnation::Departed(SemanticPastIncarnationHandle(1))
    );
    assert_eq!(
        b,
        SemanticIncarnation::Departed(SemanticPastIncarnationHandle(2))
    );
    assert_eq!(bindings.bind(&engine, &context, second).unwrap(), a);
}

#[test]
fn semantic_incarnations_export_real_departure_without_successor_lineage() {
    for churn in [false, true] {
        let position = super::references::bounced(false, churn);
        for viewer in [PlayerId(1), PlayerId(2)] {
            let graph = position.references(viewer).unwrap();
            assert_eq!(
                graph.snapshots[0].incarnation,
                SemanticIncarnation::Departed(SemanticPastIncarnationHandle(1))
            );
            let returned = position.position.engine.objects_in(
                position
                    .position
                    .engine
                    .location(ZoneKind::Hand, Some(PlayerId(1))),
            );
            assert_eq!(returned.len(), 1);
            // A currently visible same-card successor is a different incarnation.
            if viewer == PlayerId(1) {
                let successor = position
                    .context(viewer)
                    .unwrap()
                    .bound_object(returned[0])
                    .unwrap();
                assert_ne!(
                    graph.snapshots[0].incarnation,
                    SemanticIncarnation::Present(successor)
                );
            }
        }
    }
}

#[test]
fn semantic_incarnations_refuse_obscured_identity_and_private_capture_links() {
    let position = super::references::bounced(false, false);
    let mut engine = (*position.position.engine).clone();
    let id = engine
        .state
        .last_known
        .iter()
        .find(|(_, snapshot)| matches!(snapshot.object.role, ObjectRole::Permanent(_)))
        .unwrap()
        .0;
    let object = engine.rules_query().last_known(id).unwrap().object.id;
    let location = engine.rules_query().last_known(id).unwrap().object.location;
    for visibility in [
        VisibilityPolicy::OwnerOnly,
        VisibilityPolicy::Hidden,
        VisibilityPolicy::TopPublic,
    ] {
        let mut obscured = engine.clone();
        obscured
            .state
            .instances
            .get_mut(obscured.state.root_game)
            .unwrap()
            .regions
            .get_mut(location.region)
            .unwrap()
            .visibility = visibility;
        let context = context(&obscured, PlayerId(1));
        assert!(
            obscured
                .stack_ability_source(
                    PlayerId(1),
                    &ObjectReference::LastKnown(id),
                    &mut ViewerProjection::new(PlayerId(1), 1)
                )
                .is_some()
        );
        assert_eq!(
            Incarnations::default().bind(&obscured, &context, id),
            Err(SimulationError::IncompleteKnowledge)
        );
        assert!(obscured.semantic_reference_graph(PlayerId(1)).is_err());
    }
    let context = context(&engine, PlayerId(1));
    std::sync::Arc::make_mut(&mut engine.state.last_known).edit(id, |snapshot| {
        snapshot.visibility = crate::state::VisibilityScope::Private;
    });
    assert_eq!(
        Incarnations::default().bind(&engine, &context, id),
        Err(SimulationError::IncompleteKnowledge)
    );
    assert!(engine.rules_query().object(object).is_none());

    // A real private hand departure is visible to its owner, but the capture
    // alone is not a general observation-epoch continuity certificate.
    let mut private = super::engine();
    let hand = private.location(ZoneKind::Hand, Some(PlayerId(1)));
    let card = private.objects_in(hand)[0];
    let id = LastKnownId::from_index(u32::try_from(private.state.last_known.len()).unwrap());
    let batch = private
        .zone_batch(&[ZoneChangeRequest::move_to(
            card,
            private.state.active_game_id(),
            private.location(ZoneKind::Graveyard, Some(PlayerId(1))),
            RegionPlacement::Top,
            ObjectRole::ZoneCard,
        )])
        .unwrap();
    commit(&mut private, MagicEventKind::ZoneChanged(batch));
    let context = self::context(&private, PlayerId(1));
    assert!(
        private
            .stack_ability_source(
                PlayerId(1),
                &ObjectReference::LastKnown(id),
                &mut ViewerProjection::new(PlayerId(1), 1)
            )
            .is_some()
    );
    assert_eq!(
        Incarnations::default().bind(&private, &context, id),
        Err(SimulationError::IncompleteKnowledge)
    );
}
