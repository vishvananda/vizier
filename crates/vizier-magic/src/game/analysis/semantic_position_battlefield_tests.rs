use super::scalars::action;
use super::trigger_payload::handle;
use super::*;
use crate::{SemanticIncarnation, SemanticObjectReference, SimulationActionKind, SimulationTarget};

fn initialized(churn: bool, count: i64) -> SemanticPosition {
    let mut setup = super::references::setup_with_growth(churn, false);
    let engine = setup.engine();
    let definition = engine.pack.id_for_name("Prodigal Sorcerer").unwrap();
    let object = *engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .find(|id| engine.card_definition(**id) == Some(definition))
        .unwrap();
    setup
        .stage(vec![MagicEventKind::ObjectCounterChanged {
            object,
            kind: crate::game::PLUS_ONE_PLUS_ONE_COUNTER,
            before: 0.into(),
            after: count.into(),
            by: None,
        }])
        .unwrap();
    HypotheticalPosition::new(setup.finish().unwrap(), 114, BTreeMap::new())
        .into_semantic_position()
        .unwrap()
}

#[test]
fn semantic_battlefield_shares_components_and_retains_real_future_actions() {
    let position = initialized(false, 3);
    let before = position.position.engine.serialization_record();
    let source = handle(&position, "Prodigal Sorcerer", ZoneKind::Battlefield);
    let graph = position.references(PlayerId(1)).unwrap();
    let card = graph
        .battlefield
        .iter()
        .find(|card| card.handle == source)
        .unwrap();
    assert_eq!(card.incarnation, SemanticIncarnation::Present(source));
    assert_eq!(card.characteristics.power, Some(4.into()));
    assert_eq!(card.characteristics.toughness, Some(4.into()));
    assert!(!card.permanent.as_ref().unwrap().tapped);
    assert_eq!(card.owner, PlayerId(1));
    assert!(graph.snapshots.is_empty());
    assert_eq!(
        graph.battlefield.len(),
        position.observe(PlayerId(1)).unwrap().battlefield.len()
    );

    // A separate fixture engine installs the exported counters through normal
    // setup events. This proves this component, not complete root reconstruction.
    let count = card.counters[&crate::game::PLUS_ONE_PLUS_ONE_COUNTER].get();
    let fresh = initialized(true, count);
    for root in [&position, &fresh] {
        let source = handle(root, "Prodigal Sorcerer", ZoneKind::Battlefield);
        let next = action(
            root,
            SimulationActionKind::ActivateAbility { source, ordinal: 0 },
        );
        let next = super::references::choose_target(&next, SimulationTarget::Player(PlayerId(2)));
        let graph = next.references(PlayerId(1)).unwrap();
        assert!(
            graph
                .battlefield
                .iter()
                .find(|card| card.handle == source)
                .unwrap()
                .permanent
                .as_ref()
                .unwrap()
                .tapped
        );
        assert_eq!(
            graph.stack[0].references.source,
            Some(SemanticObjectReference::Present(source))
        );
        let next = action(
            &action(&next, SimulationActionKind::Pass),
            SimulationActionKind::Pass,
        );
        assert_eq!(
            next.position.engine.player(PlayerId(2)).unwrap().life.get(),
            19
        );
    }
    assert_eq!(position.position.engine.serialization_record(), before);
}

#[test]
fn semantic_battlefield_ignores_hidden_churn_and_shares_live_attachment_endpoints() {
    let first = initialized(false, 3);
    let twin = initialized(true, 3);
    for viewer in [PlayerId(1), PlayerId(2)] {
        assert_eq!(
            first
                .position
                .engine
                .semantic_reference_graph(viewer)
                .unwrap(),
            twin.position
                .engine
                .semantic_reference_graph(viewer)
                .unwrap()
        );
    }
    let attached = super::cost_sources::attached(false);
    let graph = attached.references(PlayerId(1)).unwrap();
    let relations = graph
        .battlefield
        .iter()
        .flat_map(|object| &object.relations)
        .collect::<Vec<_>>();
    assert_eq!(relations.len(), 2);
    for relation in relations {
        for endpoint in [&relation.from, &relation.to] {
            let crate::state::RelationEndpoint::Object(SemanticObjectReference::Present(handle)) =
                endpoint
            else {
                panic!("live attachment endpoint");
            };
            assert!(graph.battlefield.iter().any(|card| card.handle == *handle));
        }
    }
}

#[test]
fn semantic_battlefield_rejects_unbounded_live_counters() {
    let position = initialized(false, 3);
    let mut engine = (*position.position.engine).clone();
    let id = engine.objects_in(engine.location(ZoneKind::Battlefield, None))[0];
    engine.state.objects_mut().get_mut(id).unwrap().counters = (0..1025)
        .map(|index| (crate::state::CounterKindId(index), 1.into()))
        .collect();
    assert!(matches!(
        engine.semantic_reference_graph(PlayerId(1)),
        Err(SimulationError::WorkBudget)
    ));
}

#[test]
fn semantic_battlefield_requires_full_public_visibility_and_bounds_rows() {
    let position = initialized(false, 3);
    let engine = &position.position.engine;
    let (mut context, _) = crate::game::analysis::simulation_actions::Context::semantic_seed(
        engine,
        &BTreeMap::new(),
        PlayerId(1),
    )
    .unwrap();
    let first = context.view.battlefield[0].clone();
    context.view.battlefield = vec![first; 257];
    assert!(matches!(
        crate::game::analysis::semantic_references::export(engine, &context),
        Err(SimulationError::WorkBudget)
    ));
    let (context, _) = crate::game::analysis::simulation_actions::Context::semantic_seed(
        engine,
        &BTreeMap::new(),
        PlayerId(1),
    )
    .unwrap();
    for visibility in [
        crate::state::VisibilityPolicy::OwnerOnly,
        crate::state::VisibilityPolicy::Hidden,
        crate::state::VisibilityPolicy::TopPublic,
    ] {
        let mut private = (**engine).clone();
        let region = private.location(ZoneKind::Battlefield, None).region;
        private
            .state
            .instances
            .get_mut(private.state.root_game)
            .unwrap()
            .regions
            .get_mut(region)
            .unwrap()
            .visibility = visibility;
        // Even a retained definition-visible binding cannot authorize the rest.
        assert!(matches!(
            crate::game::analysis::semantic_references::export(&private, &context),
            Err(SimulationError::IncompleteKnowledge)
        ));
    }
    let mut face_down = (**engine).clone();
    let object = face_down.objects_in(face_down.location(ZoneKind::Battlefield, None))[0];
    let crate::state::Representation::CardLike(card) = &mut face_down
        .state
        .objects_mut()
        .get_mut(object)
        .unwrap()
        .representation
    else {
        panic!("card");
    };
    card.face.face_down = Some(crate::state::RuleTag(707));
    assert!(matches!(
        crate::game::analysis::semantic_references::export(&face_down, &context),
        Err(SimulationError::IncompleteKnowledge)
    ));
}
