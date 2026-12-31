use super::scalars::{action, answer};
use super::trigger_payload::handle;
use super::*;
use crate::game::semantic_setup::SemanticSetup;
use crate::state::{
    DesignationOccurrenceId, DesignationState, Duration, ObjectReference, RulesSource, TypedValue,
    VariableId,
};
use crate::{SemanticCostSource, SemanticDecisionKind, SimulationActionKind, SimulationTarget};

fn original() -> SemanticPosition {
    let pack = CardPack::from_json_lines(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/analysis/stored-choice-history.jsonl"
    )))
    .unwrap();
    let deck = ["Shapeshifter", "Lightning Bolt", "Unsummon"]
        .map(|name| pack.id_for_name(name).unwrap())
        .to_vec();
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId([105; 16]),
        [105; 32],
        pack,
        [(PlayerId(1), deck.clone()), (PlayerId(2), deck)],
        3,
    )
    .unwrap();
    engine
        .state
        .instances
        .get_mut(engine.state.root_game)
        .unwrap()
        .players
        .get_mut(&PlayerId(1))
        .unwrap()
        .unlimited_mana = true;
    engine.initial_state = crate::game::share_state(engine.state.clone());
    let mut position = HypotheticalPosition::new(engine, 105, BTreeMap::new())
        .into_semantic_position()
        .unwrap();
    let card = handle(&position, "Shapeshifter", ZoneKind::Hand);
    position = action(&position, SimulationActionKind::Cast(card));
    position = action(
        &action(&position, SimulationActionKind::Pass),
        SimulationActionKind::Pass,
    );
    position = answer(
        &position,
        SemanticDecisionKind::Variables(vec![(VariableId(0), 6.into())]),
    );
    let target = handle(&position, "Shapeshifter", ZoneKind::Battlefield);
    for name in ["Lightning Bolt", "Unsummon"] {
        let spell = handle(&position, name, ZoneKind::Hand);
        position = action(&position, SimulationActionKind::Cast(spell));
        position = super::references::choose_target(&position, SimulationTarget::Card(target));
    }
    action(
        &action(&position, SimulationActionKind::Pass),
        SimulationActionKind::Pass,
    )
}

fn reconstruct(pack: CardPack, record: &crate::SemanticDesignation) -> MagicEngine {
    reconstruct_with_source(pack, record, false)
}

fn reconstruct_with_source(
    pack: CardPack,
    record: &crate::SemanticDesignation,
    self_source: bool,
) -> MagicEngine {
    let card = pack.id_for_name("Shapeshifter").unwrap();
    let engine = MagicEngine::new(
        MatchId([106; 16]),
        [106; 32],
        pack,
        [(PlayerId(1), vec![card]), (PlayerId(2), vec![card])],
    )
    .unwrap();
    let mut setup = SemanticSetup::new(engine).unwrap();
    let engine = setup.engine();
    let object = engine.objects_in(engine.location(ZoneKind::Library, Some(PlayerId(1))))[0];
    let batch = engine
        .zone_batch(&[ZoneChangeRequest::move_to(
            object,
            engine.state.active_game_id(),
            engine.location(ZoneKind::Battlefield, None),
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
    let engine = setup.engine();
    let object = engine.objects_in(engine.location(ZoneKind::Battlefield, None))[0];
    let mut local: DesignationState = record
        .try_map_references(
            |_| Ok::<_, ()>(DesignationOccurrenceId(1)),
            |value| value.try_map_references(|_| Err(()), |never| match *never {}),
            |source| match source {
                SemanticCostSource::Rule(rule) => Ok(RulesSource::Rule(*rule)),
                _ => Err(()),
            },
            |_| Ok(engine.state.next_timestamp),
            |duration| {
                duration.try_map_references(
                    |_| Err(()),
                    |_| Err(()),
                    |_| Err(()),
                    |(), (), _| Err(()),
                )
            },
        )
        .unwrap();
    if self_source {
        local.source = RulesSource::Object(ObjectReference::Live(object));
    }
    setup
        .stage(vec![MagicEventKind::ObjectDesignationsChanged {
            object,
            before: vec![].into(),
            after: vec![local].into(),
        }])
        .unwrap();
    setup.finish().unwrap()
}

#[test]
fn semantic_designations_reconstruct_real_entry_choice_after_bounce() {
    use crate::game::evaluator::RuntimeQueries;
    let position = original();
    let before = position.position.engine.serialization_record();
    let graph = position.references(PlayerId(1)).unwrap();
    assert_eq!(graph.snapshots.len(), 1);
    let records = &graph.snapshots[0].designations;
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].value, TypedValue::Integer(6.into()));
    assert_eq!(records[0].duration, Duration::Permanent);
    assert_eq!(
        position.references(PlayerId(2)).unwrap().snapshots[0].designations,
        *records
    );
    let engine = reconstruct(position.position.engine.pack.clone(), &records[0]);
    let object = engine.objects_in(engine.location(ZoneKind::Battlefield, None))[0];
    assert_eq!(
        engine
            .rules_query()
            .object_stored_integer(&ObjectReference::Live(object), 0, 0),
        Some(6)
    );
    let characteristics = engine
        .rules_query()
        .current_characteristics(object)
        .unwrap();
    assert_eq!(characteristics.power, Some(6.into()));
    assert_eq!(characteristics.toughness, Some(1.into()));
    vizier_core::ValidateDomain::validate(&engine.state).unwrap();
    crate::state::validate_pinned_content(&engine.state, &engine.pack).unwrap();
    let resolved = action(
        &action(&position, SimulationActionKind::Pass),
        SimulationActionKind::Pass,
    );
    assert!(resolved.observe(PlayerId(1)).unwrap().stack.is_empty());
    assert_eq!(position.position.engine.serialization_record(), before);
}

#[test]
fn recipient_root_rebuilds_a_current_stored_choice() {
    let position = original();
    let graph = position.references(PlayerId(1)).unwrap();
    let record = &graph.snapshots[0].designations[0];
    let engine = reconstruct(position.position.engine.pack.clone(), record);
    for viewer in [PlayerId(1), PlayerId(2)] {
        let graph = engine.semantic_reference_graph(viewer).unwrap();
        let mut hypothesis = crate::SemanticRootHypothesis {
            rights: engine.recipient_hidden_rights(viewer).unwrap(),
            ..crate::SemanticRootHypothesis::default()
        };
        for player in [PlayerId(1), PlayerId(2)] {
            let (library, hand) = engine.hidden_zone_cards(player);
            hypothesis.libraries.insert(player, library);
            hypothesis.hands.insert(player, hand);
        }
        let root = MagicEngine::from_semantic_graph(
            MatchId([107; 16]),
            [107; 32],
            engine.pack.clone(),
            &graph,
            &hypothesis,
        )
        .unwrap();
        assert_eq!(root.semantic_reference_graph(viewer).unwrap(), graph);
    }
}

#[test]
fn recipient_root_binds_a_permanents_own_chosen_number_source() {
    let position = original();
    let graph = position.references(PlayerId(1)).unwrap();
    let record = &graph.snapshots[0].designations[0];
    let engine = reconstruct_with_source(position.position.engine.pack.clone(), record, true);
    for viewer in [PlayerId(1), PlayerId(2)] {
        let graph = engine.semantic_reference_graph(viewer).unwrap();
        let mut hypothesis = crate::SemanticRootHypothesis {
            rights: engine.recipient_hidden_rights(viewer).unwrap(),
            ..crate::SemanticRootHypothesis::default()
        };
        for player in [PlayerId(1), PlayerId(2)] {
            let (library, hand) = engine.hidden_zone_cards(player);
            hypothesis.libraries.insert(player, library);
            hypothesis.hands.insert(player, hand);
        }
        let root = MagicEngine::from_semantic_graph(
            MatchId([108; 16]),
            [108; 32],
            engine.pack.clone(),
            &graph,
            &hypothesis,
        )
        .expect("self-sourced designation root");
        assert_eq!(root.semantic_reference_graph(viewer).unwrap(), graph);
    }
}

fn snapshot(engine: &MagicEngine) -> crate::state::LastKnownId {
    engine
        .state
        .last_known
        .iter()
        .find(|(_, snapshot)| {
            snapshot
                .object
                .designations
                .iter()
                .any(|value| value.kind == crate::state::CHOSEN_INTEGER_DESIGNATION)
        })
        .unwrap()
        .0
}

#[test]
fn semantic_designations_ignore_private_occurrence_ids_and_reject_bad_records() {
    let position = original();
    let engine = &position.position.engine;
    let id = snapshot(engine);
    let graph = engine.semantic_reference_graph(PlayerId(1)).unwrap();
    let mut twin = (**engine).clone();
    std::sync::Arc::make_mut(&mut twin.state.last_known).edit(id, |snapshot| {
        snapshot.object.designations[0].id = DesignationOccurrenceId(9000);
    });
    assert_eq!(graph, twin.semantic_reference_graph(PlayerId(1)).unwrap());
    for case in 0..5 {
        let mut bad = (**engine).clone();
        std::sync::Arc::make_mut(&mut bad.state.last_known).edit(id, |snapshot| {
            let record = snapshot.object.designations[0].clone();
            match case {
                0 => {
                    snapshot.object.designations[0].kind =
                        crate::state::DesignationKindId(u32::MAX);
                }
                1 => snapshot.object.designations[0].value = TypedValue::Bool(true),
                2 => {
                    snapshot.object.designations[0].duration =
                        Duration::UntilEvent(vizier_core::EventSeq(9000));
                }
                3 => snapshot.object.designations = vec![record; 2].into(),
                _ => snapshot.object.designations = vec![record; 1025].into(),
            }
        });
        let result = bad.semantic_reference_graph(PlayerId(1));
        if case == 4 {
            assert_eq!(result, Err(SimulationError::WorkBudget));
        } else {
            assert!(result.is_err());
        }
    }
}
