use super::*;
use crate::game::analysis::semantic_locations::Locations;
use crate::state::{
    ObjectLocation, RegionConfiguration, RegionContainerConfiguration, RegionContainerKind,
    RegionOrder, RegionScope, VisibilityPolicy,
};
use crate::{SemanticContainerHandle, SemanticLocation, SemanticLocations, SemanticRegionHandle};

fn metadata(
    engine: &MagicEngine,
    locations: &[ObjectLocation],
) -> (SemanticLocations, Vec<SemanticLocation>) {
    let mut builder = Locations::default();
    let bindings = locations
        .iter()
        .map(|location| builder.bind(engine, location).unwrap())
        .collect();
    (builder.finish(), bindings)
}

#[test]
fn semantic_locations_rebind_real_departed_source_through_fresh_setup() {
    let position = super::references::bounced(false, false);
    let source = &position.position.engine;
    let before = source.serialization_record();
    let graph = position.references(PlayerId(1)).unwrap();
    let snapshot = &graph.snapshots[0];
    // Public zones bind every public region; the snapshot's is the battlefield.
    let region = graph
        .locations
        .regions
        .iter()
        .find(|region| region.handle == snapshot.location.region)
        .unwrap();
    assert_eq!(region.configuration.kind, ZoneKind::Battlefield);
    let definition = snapshot.representation.card_definition().unwrap();
    let local = MagicEngine::new(
        MatchId([109; 16]),
        [109; 32],
        source.pack.clone(),
        [
            (PlayerId(2), vec![definition]),
            (PlayerId(1), vec![definition]),
        ],
    )
    .unwrap();
    let bindings = graph.locations.bind_existing(&local).unwrap();
    let destination = bindings.location(&snapshot.location).unwrap();
    let mut setup = crate::game::semantic_setup::SemanticSetup::new(local).unwrap();
    let engine = setup.engine();
    let object = engine.objects_in(engine.location(ZoneKind::Library, Some(PlayerId(1))))[0];
    let batch = engine
        .zone_batch(&[ZoneChangeRequest::move_to(
            object,
            engine.state.active_game_id(),
            destination,
            RegionPlacement::Top,
            crate::game::actions::permanent(
                PlayerId(1),
                engine.active_flow().turn.started_at,
                false,
            ),
        )])
        .unwrap();
    setup
        .stage(vec![MagicEventKind::ZoneChanged(batch)])
        .unwrap();
    let mut engine = setup.finish().unwrap();
    let object = engine.objects_in(destination)[0];
    assert_eq!(
        engine.rules_query().object(object).unwrap().location,
        destination
    );
    assert_eq!(
        engine.current_characteristics(object).unwrap().power,
        snapshot.characteristics.power
    );
    let hand = engine.location(ZoneKind::Hand, Some(PlayerId(1)));
    let batch = engine
        .zone_batch(&[ZoneChangeRequest::move_to(
            object,
            engine.state.active_game_id(),
            hand,
            RegionPlacement::Top,
            ObjectRole::ZoneCard,
        )])
        .unwrap();
    commit(&mut engine, MagicEventKind::ZoneChanged(batch));
    assert!(engine.objects_in(destination).is_empty());
    assert_eq!(engine.objects_in(hand).len(), 1);
    vizier_core::ValidateDomain::validate(&engine.state).unwrap();
    crate::state::validate_pinned_content(&engine.state, &engine.pack).unwrap();
    assert_eq!(source.serialization_record(), before);
}

#[test]
fn semantic_locations_preserve_scopes_without_private_membership_or_epochs() {
    let engine = engine();
    let locations = [
        engine.location(ZoneKind::Stack, None),
        engine.location(ZoneKind::Hand, Some(PlayerId(1))),
        engine.location(ZoneKind::Hand, Some(PlayerId(2))),
        engine.location(ZoneKind::Library, Some(PlayerId(2))),
    ];
    let (graph, handles) = metadata(&engine, &locations);
    assert_eq!(graph.regions[0].configuration.scope, RegionScope::Flow(()));
    assert_eq!(
        graph.regions[1].configuration.scope,
        RegionScope::Player(PlayerId(1))
    );
    assert_ne!(handles[1], handles[2]);
    let mut twin = engine.clone();
    for location in locations {
        let region = twin
            .state
            .instances
            .get_mut(twin.state.root_game)
            .unwrap()
            .regions
            .get_mut(location.region)
            .unwrap();
        region.identity_epoch = 90_000;
        region.loose_objects.reverse();
    }
    assert_eq!(metadata(&twin, &locations).0, graph);
    let bindings = graph.bind_existing(&twin).unwrap();
    for (handle, expected) in handles.iter().zip(locations) {
        assert_eq!(bindings.location(handle).unwrap(), expected);
    }
    let mut bad = graph.clone();
    bad.regions[0].configuration.order = RegionOrder::Cyclic;
    assert!(bad.bind_existing(&twin).is_err());
    let mut bad = graph.clone();
    bad.regions[0].configuration.scope = RegionScope::Player(PlayerId(77));
    assert!(bad.bind_existing(&twin).is_err());
    let mut bad = graph.clone();
    bad.regions.push(bad.regions[0].clone());
    assert!(bad.bind_existing(&twin).is_err());
    let mut bad = graph.clone();
    bad.regions[0].handle = SemanticRegionHandle(0);
    assert!(bad.bind_existing(&twin).is_err());
    let mut bad = graph.clone();
    let mut aliased = bad.regions[0].clone();
    aliased.handle = SemanticRegionHandle(999);
    bad.regions.push(aliased);
    assert!(bad.bind_existing(&twin).is_err());
    let mut bad = graph.clone();
    bad.regions = vec![graph.regions[0].clone(); 1025];
    assert!(matches!(
        bad.bind_existing(&twin),
        Err(SimulationError::WorkBudget)
    ));
}

fn container(
    engine: &mut MagicEngine,
    kind: ZoneKind,
    configuration: RegionContainerConfiguration,
) -> ObjectLocation {
    let mut location = engine.location(kind, Some(PlayerId(1)));
    let region = engine
        .state
        .instances
        .get_mut(engine.state.root_game)
        .unwrap()
        .regions
        .get_mut(location.region)
        .unwrap();
    location.container = Some(
        region
            .containers
            .insert_with(|id| configuration.empty_container(id))
            .unwrap(),
    );
    location
}

fn configuration(kind: RegionContainerKind) -> RegionContainerConfiguration {
    RegionContainerConfiguration {
        kind,
        order: RegionOrder::TopAtEnd,
        visibility: VisibilityPolicy::OwnerOnly,
    }
}

#[test]
fn semantic_locations_scope_container_identity_and_reject_ambiguous_matches() {
    let mut source = engine();
    let hand = container(
        &mut source,
        ZoneKind::Hand,
        configuration(RegionContainerKind::FaceDownGroup),
    );
    let graveyard = container(
        &mut source,
        ZoneKind::Graveyard,
        configuration(RegionContainerKind::Sprocket),
    );
    assert_eq!(hand.container, graveyard.container);
    let (graph, handles) = metadata(&source, &[hand, graveyard, hand]);
    assert_eq!(handles[0], handles[2]);
    assert_eq!(handles[0].container, Some(SemanticContainerHandle(1)));
    assert_eq!(handles[1].container, Some(SemanticContainerHandle(1)));
    let mut local = engine();
    container(
        &mut local,
        ZoneKind::Hand,
        configuration(RegionContainerKind::SchemeDeck),
    );
    let new_hand = container(
        &mut local,
        ZoneKind::Hand,
        configuration(RegionContainerKind::FaceDownGroup),
    );
    let new_graveyard = container(
        &mut local,
        ZoneKind::Graveyard,
        configuration(RegionContainerKind::Sprocket),
    );
    assert_ne!(new_hand.container, new_graveyard.container);
    let bindings = graph.bind_existing(&local).unwrap();
    assert_eq!(bindings.location(&handles[0]).unwrap(), new_hand);
    assert_eq!(bindings.location(&handles[1]).unwrap(), new_graveyard);
    let mut forged = handles[0];
    forged.container = Some(SemanticContainerHandle(2));
    assert!(bindings.location(&forged).is_err());
    container(
        &mut local,
        ZoneKind::Hand,
        configuration(RegionContainerKind::FaceDownGroup),
    );
    assert!(graph.bind_existing(&local).is_err());
    let mut duplicate = graph.clone();
    let repeated = duplicate.regions[0].containers[0].clone();
    duplicate.regions[0].containers.push(repeated);
    assert!(duplicate.bind_existing(&source).is_err());
}

#[test]
fn semantic_locations_bound_total_nodes_and_reject_invalid_historical_locations() {
    let mut engine = engine();
    let mut builder = Locations::default();
    for _ in 0..1023 {
        let location = container(
            &mut engine,
            ZoneKind::Hand,
            configuration(RegionContainerKind::FaceDownGroup),
        );
        builder.bind(&engine, &location).unwrap();
    }
    let excess = container(
        &mut engine,
        ZoneKind::Hand,
        configuration(RegionContainerKind::FaceDownGroup),
    );
    assert_eq!(
        builder.bind(&engine, &excess),
        Err(SimulationError::WorkBudget)
    );
    let graph = builder.finish();
    assert_eq!(graph.regions[0].containers.len(), 1023);
    let mut oversized = graph.clone();
    oversized.regions[0]
        .containers
        .push(graph.regions[0].containers[0].clone());
    assert!(matches!(
        oversized.bind_existing(&engine),
        Err(SimulationError::WorkBudget)
    ));
    let position = super::references::bounced(false, false);
    let source = &position.position.engine;
    let id = source
        .state
        .last_known
        .iter()
        .find(|(_, snapshot)| matches!(snapshot.object.role, ObjectRole::Permanent(_)))
        .unwrap()
        .0;
    let mut bad = (**source).clone();
    let hand = bad.location(ZoneKind::Hand, Some(PlayerId(1)));
    std::sync::Arc::make_mut(&mut bad.state.last_known)
        .edit(id, |snapshot| snapshot.object.location = hand);
    assert!(bad.semantic_reference_graph(PlayerId(1)).is_err());
}

#[test]
fn semantic_locations_shared_configuration_and_scoped_mapper_preserve_rules() {
    let value = RegionConfiguration {
        kind: ZoneKind::Stack,
        scope: RegionScope::Flow(88u32),
        order: RegionOrder::TopAtEnd,
        visibility: VisibilityPolicy::Public,
    };
    let mapped = value.try_map_flow(|flow| Ok::<_, ()>(*flow + 1)).unwrap();
    assert_eq!(mapped.scope, RegionScope::Flow(89));
    assert_eq!(mapped.order, value.order);
    assert_eq!(mapped.visibility, value.visibility);
    let native = value
        .try_map_flow(|_| Ok::<_, ()>(engine().active_flow_id()))
        .unwrap();
    let region: crate::state::RegionState =
        native.empty_region(crate::state::RegionId::from_index(11));
    assert_eq!(region.configuration(), native);
    assert!(region.loose_objects.is_empty());
    assert!(region.containers.is_empty());
    assert_eq!(region.identity_epoch, 0);
    for parent in [10u32, 20] {
        let location = ObjectLocation {
            region: parent,
            container: Some(1u32),
        };
        let mapped = location
            .try_map_references(
                |id| Ok::<_, ()>(*id + 5),
                |region, child| Ok(*region + *child),
            )
            .unwrap();
        assert_eq!(mapped.region, parent + 5);
        assert_eq!(mapped.container, Some(parent + 1));
        let loose: ObjectLocation<u32, u32> = ObjectLocation {
            region: parent,
            container: None,
        };
        assert_eq!(
            loose
                .try_map_references(|id| Ok::<_, ()>(*id), |_, _| Err::<u32, _>(()))
                .unwrap(),
            loose
        );
    }
}
