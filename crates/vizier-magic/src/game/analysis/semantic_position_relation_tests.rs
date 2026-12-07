use super::scalars::action;
use super::*;
use crate::state::{LastKnownId, ObjectReference, RelationEndpoint, RelationKind, RulesSource};
use crate::{SemanticObjectReference, SemanticRelationSnapshot, SimulationActionKind};

fn source(engine: &MagicEngine) -> ObjectReference {
    let object = engine.objects_in(engine.location(ZoneKind::Stack, None))[0];
    let ObjectRole::StackAbility(ability) = &engine.rules_query().object(object).unwrap().role
    else {
        panic!("ability");
    };
    let RulesSource::Object(mut source) = ability.activation_cost.as_ref().unwrap().reductions[0]
        .source
        .clone()
    else {
        panic!("source");
    };
    engine
        .rules_query()
        .resume_information_reference(&mut source)
        .unwrap();
    source
}

fn past(engine: &MagicEngine) -> LastKnownId {
    let ObjectReference::LastKnown(id) = source(engine) else {
        panic!("past");
    };
    id
}

fn assert_attachment(position: &SemanticPosition) {
    for viewer in [PlayerId(1), PlayerId(2)] {
        let graph = position.references(viewer).unwrap();
        assert_eq!(graph.snapshots.len(), 1);
        let snapshot = &graph.snapshots[0];
        assert_eq!(snapshot.relations.len(), 1);
        let relation = &snapshot.relations[0];
        assert_eq!(relation.kind, RelationKind::Attachment);
        assert_eq!(
            relation.from,
            RelationEndpoint::Object(SemanticObjectReference::Snapshot(snapshot.handle))
        );
        assert_eq!(
            Some(match relation.to {
                RelationEndpoint::Object(target) => target,
                _ => panic!("target"),
            }),
            graph.stack[0].references.source
        );
        // Explicit independent local relation bindings, without a private object
        // ID in the semantic record. Full historical-object construction is separate.
        let local_source = ObjectId::from_parts(80, 3);
        let local_target = ObjectId::from_parts(90, 4);
        let local = relation
            .try_map_endpoints(|endpoint| {
                if endpoint == &relation.from {
                    Ok::<_, ()>(RelationEndpoint::Object(local_source))
                } else if endpoint == &relation.to {
                    Ok(RelationEndpoint::Object(local_target))
                } else {
                    Err(())
                }
            })
            .unwrap();
        assert_eq!(local.from, RelationEndpoint::Object(local_source));
        assert_eq!(local.to, RelationEndpoint::Object(local_target));
        assert_eq!(local.kind, RelationKind::Attachment);
    }
}

#[test]
fn semantic_relations_preserve_real_departed_aura_attachment() {
    let position = super::cost_sources::departed(false);
    let before = position.position.engine.serialization_record();
    assert_attachment(&position);
    let next = action(
        &action(&position, SimulationActionKind::Pass),
        SimulationActionKind::Pass,
    );
    assert!(next.observe(PlayerId(1)).unwrap().stack.is_empty());
    assert_eq!(hand(next.context(PlayerId(1)).unwrap()).len(), 1);
    assert_eq!(position.position.engine.serialization_record(), before);
}

#[test]
fn semantic_relations_bind_snapshot_self_even_when_source_is_still_live() {
    let position = super::cost_sources::attached(false);
    let mut engine = (*position.position.engine).clone();
    let ObjectReference::Live(object) = source(&engine) else {
        panic!("live");
    };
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
    std::sync::Arc::make_mut(&mut engine.state.last_known)
        .insert(snapshot)
        .unwrap();
    let stack = engine.objects_in(engine.location(ZoneKind::Stack, None))[0];
    let ObjectRole::StackAbility(ability) =
        &mut engine.state.objects_mut().get_mut(stack).unwrap().role
    else {
        panic!("ability");
    };
    ability.activation_cost.as_mut().unwrap().reductions[0].source =
        RulesSource::Object(ObjectReference::LastKnown(id));
    vizier_core::ValidateDomain::validate(&engine.state).unwrap();
    let position = HypotheticalPosition::new(engine, 103, BTreeMap::new())
        .into_semantic_position()
        .unwrap();
    assert!(
        position
            .position
            .engine
            .rules_query()
            .object(object)
            .is_some()
    );
    assert_attachment(&position);
}

#[test]
fn semantic_relations_reject_hidden_foreign_unrelated_and_excessive_endpoints() {
    let position = super::cost_sources::departed(false);
    let original = &position.position.engine;
    let id = past(original);
    let hidden = original.objects_in(original.location(ZoneKind::Library, Some(PlayerId(2))))[0];
    let attached_to = original.rules_query().last_known(id).unwrap().relations[0].to;
    let unrelated = *original
        .objects_in(original.location(ZoneKind::Battlefield, None))
        .iter()
        .find(|object| RelationEndpoint::Object(**object) != attached_to)
        .unwrap();
    for case in 0..6 {
        let mut engine = (**original).clone();
        std::sync::Arc::make_mut(&mut engine.state.last_known).edit(id, |snapshot| {
            let relation = &mut snapshot.relations[0];
            match case {
                0 => relation.to = RelationEndpoint::Object(hidden),
                1 => relation.to = RelationEndpoint::Player(PlayerId(99)),
                2 => {
                    relation.kind = RelationKind::Paired;
                    relation.to = RelationEndpoint::Player(PlayerId(1));
                }
                3 => relation.to = relation.from,
                4 => relation.from = RelationEndpoint::Object(unrelated),
                _ => snapshot.relations = vec![relation.clone(); 1025],
            }
        });
        let result = engine.semantic_reference_graph(PlayerId(1));
        if case == 5 {
            assert_eq!(result, Err(SimulationError::WorkBudget));
        } else {
            assert!(result.is_err());
        }
    }
}

#[test]
fn semantic_relations_preserve_order_and_occurrence_multiplicity() {
    let position = super::cost_sources::departed(false);
    let mut engine = (*position.position.engine).clone();
    let id = past(&engine);
    std::sync::Arc::make_mut(&mut engine.state.last_known).edit(id, |snapshot| {
        let attachment = snapshot.relations[0].clone();
        let mut goad = attachment.clone();
        goad.kind = RelationKind::Goad;
        goad.to = RelationEndpoint::Player(PlayerId(2));
        snapshot.relations = vec![attachment.clone(), goad, attachment];
    });
    // Typed relation mapping evidence, not a claim this Aura produced a goad.
    let graph = engine.semantic_reference_graph(PlayerId(1)).unwrap();
    let relations: &[SemanticRelationSnapshot] = &graph.snapshots[0].relations;
    assert_eq!(relations.len(), 3);
    assert_eq!(relations[0], relations[2]);
    assert_eq!(relations[1].kind, RelationKind::Goad);
    assert_eq!(relations[1].to, RelationEndpoint::Player(PlayerId(2)));
}
