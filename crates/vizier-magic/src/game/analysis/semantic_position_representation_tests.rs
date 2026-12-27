use super::references::choose_target;
use super::scalars::{action, answer};
use super::trigger_payload::handle;
use super::*;
use crate::game::semantic_setup::SemanticSetup;
use crate::state::{
    CardSubstrate, ComponentArrangement, CopyState, ObjectReference, Representation,
};
use crate::{
    SemanticCardRepresentation, SemanticDecisionKind, SemanticObjectReference,
    SimulationActionKind, SimulationTarget,
};

fn resolve(position: &SemanticPosition) -> SemanticPosition {
    action(
        &action(position, SimulationActionKind::Pass),
        SimulationActionKind::Pass,
    )
}

fn cast(position: &SemanticPosition, name: &str) -> SemanticPosition {
    action(
        position,
        SimulationActionKind::Cast(handle(position, name, ZoneKind::Hand)),
    )
}

fn targeted(position: &SemanticPosition, name: &str, target: &str) -> SemanticPosition {
    let target = handle(position, target, ZoneKind::Battlefield);
    choose_target(&cast(position, name), SimulationTarget::Card(target))
}

fn initial(names: &[&str]) -> SemanticPosition {
    let pack = CardPack::from_json_lines(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/analysis/historical-representation.jsonl"
    )))
    .unwrap();
    let deck = names
        .iter()
        .map(|name| pack.id_for_name(name).unwrap())
        .collect::<Vec<_>>();
    let opening = deck.len();
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId([107; 16]),
        [107; 32],
        pack,
        [(PlayerId(1), deck.clone()), (PlayerId(2), deck)],
        opening,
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
    HypotheticalPosition::new(engine, 107, BTreeMap::new())
        .into_semantic_position()
        .unwrap()
}

fn original(departed_template: bool) -> SemanticPosition {
    let mut position = initial(&[
        "Clone",
        "Prodigal Sorcerer",
        "Giant Growth",
        "Lightning Bolt",
        "Unsummon",
        "Unsummon",
    ]);
    position = resolve(&cast(&position, "Prodigal Sorcerer"));
    position = resolve(&targeted(&position, "Giant Growth", "Prodigal Sorcerer"));
    position = resolve(&cast(&position, "Clone"));
    let template = handle(&position, "Prodigal Sorcerer", ZoneKind::Battlefield);
    position = answer(&position, SemanticDecisionKind::Object(template));
    position = targeted(&position, "Lightning Bolt", "Clone");
    position = resolve(&targeted(&position, "Unsummon", "Clone"));
    if departed_template {
        position = resolve(&targeted(&position, "Unsummon", "Prodigal Sorcerer"));
    }
    position
}

fn reconstruct(pack: CardPack, representation: &SemanticCardRepresentation) -> SemanticPosition {
    let clone = pack.id_for_name("Clone").unwrap();
    let sorcerer = pack.id_for_name("Prodigal Sorcerer").unwrap();
    let engine = MagicEngine::new(
        MatchId([108; 16]),
        [108; 32],
        pack,
        [
            (PlayerId(1), vec![clone, sorcerer]),
            (PlayerId(2), vec![sorcerer]),
        ],
    )
    .unwrap();
    let mut setup = SemanticSetup::new(engine).unwrap();
    let engine = setup.engine();
    let library = engine.location(ZoneKind::Library, Some(PlayerId(1)));
    let template = *engine
        .objects_in(library)
        .iter()
        .find(|object| engine.card_definition(**object) == Some(sorcerer))
        .unwrap();
    let role =
        crate::game::actions::permanent(PlayerId(1), engine.active_flow().turn.started_at, false);
    let batch = engine
        .zone_batch(&[ZoneChangeRequest::move_to(
            template,
            engine.state.active_game_id(),
            engine.location(ZoneKind::Battlefield, None),
            RegionPlacement::Top,
            role.clone(),
        )])
        .unwrap();
    setup
        .stage(vec![MagicEventKind::ZoneChanged(batch)])
        .unwrap();
    let engine = setup.engine();
    let template = engine.objects_in(engine.location(ZoneKind::Battlefield, None))[0];
    let clone = engine.objects_in(library)[0];
    let component = engine
        .rules_query()
        .object(clone)
        .unwrap()
        .representation
        .card_like()
        .unwrap()
        .components()[0];
    // Explicit independent fixture bindings, not an importer of a live checkpoint.
    let local: crate::state::CardLikeRepresentation = representation
        .try_map_references(
            |_| Ok::<_, ()>(ObjectReference::Live(template)),
            |_| Ok(component),
            |_| Ok(engine.active_flow().turn.started_at),
            |_| Err(()),
        )
        .unwrap();
    assert_eq!(local.card_definition(), engine.card_definition(clone));
    let batch = engine
        .zone_batch(&[ZoneChangeRequest::move_to(
            clone,
            engine.state.active_game_id(),
            engine.location(ZoneKind::Battlefield, None),
            RegionPlacement::Top,
            role,
        )
        .with_copy_state(*local.copy.unwrap())])
        .unwrap();
    setup
        .stage(vec![MagicEventKind::ZoneChanged(batch)])
        .unwrap();
    let engine = setup.finish().unwrap();
    vizier_core::ValidateDomain::validate(&engine.state).unwrap();
    crate::state::validate_pinned_content(&engine.state, &engine.pack).unwrap();
    HypotheticalPosition::new(engine, 108, BTreeMap::new())
        .into_semantic_position()
        .unwrap()
}

#[test]
fn semantic_representation_preserves_real_copy_after_both_sources_depart() {
    for departed_template in [false, true] {
        let position = original(departed_template);
        let before = position.position.engine.serialization_record();
        for viewer in [PlayerId(1), PlayerId(2)] {
            let graph = position.references(viewer).unwrap();
            // A live template keeps the setup pump, whose retained source spell
            // is its own snapshot row; a departed template took the pump with it.
            let pumps = graph
                .effects
                .iter()
                .map(|effect| match effect.source {
                    crate::SemanticCostSource::Object(SemanticObjectReference::Snapshot(pump)) => {
                        pump
                    }
                    _ => panic!("retained pump source"),
                })
                .collect::<Vec<_>>();
            assert_eq!(pumps.len(), usize::from(!departed_template));
            assert_eq!(graph.snapshots.len(), 2);
            let snapshot = &graph.snapshots[0];
            assert_eq!(
                snapshot.representation.card_definition(),
                position.position.engine.pack.id_for_name("Clone")
            );
            let copy = snapshot
                .representation
                .known()
                .unwrap()
                .copy
                .as_ref()
                .unwrap();
            assert_eq!(copy.copiable.power, Some(1.into()));
            assert_eq!(snapshot.characteristics.power, Some(1.into()));
            assert_eq!(copy.copiable.name, snapshot.characteristics.name);
            match copy.copied_from {
                SemanticObjectReference::Snapshot(source) => {
                    assert!(departed_template);
                    let template = graph
                        .snapshots
                        .iter()
                        .find(|row| row.handle == source)
                        .unwrap();
                    assert_eq!(template.characteristics.power, Some(4.into()));
                }
                SemanticObjectReference::Present(_) => assert!(!departed_template),
            }
            let local = reconstruct(
                position.position.engine.pack.clone(),
                snapshot.representation.known().unwrap(),
            );
            let clone = handle(&local, "Clone", ZoneKind::Battlefield);
            let object = local.context(PlayerId(1)).unwrap().object(clone).unwrap();
            assert_eq!(
                local
                    .position
                    .engine
                    .rules_query()
                    .current_characteristics(object)
                    .unwrap(),
                snapshot.characteristics
            );
            let activated = action(
                &local,
                SimulationActionKind::ActivateAbility {
                    source: clone,
                    ordinal: 0,
                },
            );
            let resolved = resolve(&choose_target(
                &activated,
                SimulationTarget::Player(PlayerId(2)),
            ));
            assert_eq!(
                resolved
                    .position
                    .engine
                    .player(PlayerId(2))
                    .unwrap()
                    .life
                    .get(),
                19
            );
        }
        let returned = handle(&position, "Clone", ZoneKind::Hand);
        let returned = position
            .context(PlayerId(1))
            .unwrap()
            .object(returned)
            .unwrap();
        assert!(
            position
                .position
                .engine
                .rules_query()
                .object(returned)
                .unwrap()
                .representation
                .card_like()
                .unwrap()
                .copy
                .is_none()
        );
        assert!(
            resolve(&position)
                .observe(PlayerId(1))
                .unwrap()
                .stack
                .is_empty()
        );
        assert_eq!(position.position.engine.serialization_record(), before);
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
                .representation
                .card_like()
                .is_some_and(|value| value.copy.is_some())
        })
        .unwrap()
        .0
}

#[test]
fn semantic_representation_rejects_missing_copy_facts_and_malformed_content() {
    let position = original(false);
    let engine = &position.position.engine;
    let id = snapshot(engine);
    let before = engine.serialization_record();
    let hidden = engine.objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(2))))[0];
    for case in 0..10 {
        let mut bad = (**engine).clone();
        let future = crate::state::Timestamp(engine.state.next_timestamp.0 + 1);
        std::sync::Arc::make_mut(&mut bad.state.last_known).edit(id, |snapshot| {
            let Representation::CardLike(value) = &mut snapshot.object.representation else {
                panic!("card");
            };
            let copy = value.copy.as_mut().unwrap();
            match case {
                0 => copy.copied_from = ObjectReference::Live(hidden),
                1 => copy.established_at = future,
                2 => copy
                    .copiable
                    .abilities
                    .push(vizier_content_magic::AbilityDefId::from_index(u32::MAX)),
                3 => copy.copiable.abilities = vec![copy.copiable.abilities[0]; 1025].into(),
                4 => value.face.face = vizier_content_magic::FaceDefId::from_index(u32::MAX),
                5 => value.face.face_down = Some(RuleTag(707)),
                6 => {
                    let CardSubstrate::Components { components, .. } = &mut value.substrate else {
                        panic!("components");
                    };
                    std::sync::Arc::make_mut(components).clear();
                }
                7 => copy.copiable.name = vizier_content_magic::CardNameId::from_index(u32::MAX),
                9 => {
                    copy.copiable.mana_cost =
                        Some(vizier_content_magic::CostExprId::from_index(u32::MAX));
                }
                _ => {
                    let CardSubstrate::Components {
                        components,
                        arrangement,
                        ..
                    } = &mut value.substrate
                    else {
                        panic!("components");
                    };
                    std::sync::Arc::make_mut(components)
                        .push(crate::state::CardComponentId::from_index(u32::MAX));
                    *arrangement = ComponentArrangement::Melded {
                        result: vizier_content_magic::CardDefId::from_index(u32::MAX),
                    };
                }
            }
        });
        assert!(
            bad.semantic_reference_graph(PlayerId(1)).is_err(),
            "case {case}"
        );
    }
    assert_eq!(engine.serialization_record(), before);
}

#[test]
fn semantic_representation_mapper_preserves_all_substrates_and_face_fields() {
    use crate::state::{CardLikeRepresentation, FaceOrientation, VirtualObjectKind};
    let position = original(false);
    let engine = &position.position.engine;
    let source = engine.rules_query().last_known(snapshot(engine)).unwrap();
    let native = source.object.representation.card_like().unwrap();
    let definition = native.card_definition().unwrap();
    let mut face = native.face.clone();
    face.orientation = FaceOrientation::Flipped;
    face.cast_method = Some(RuleTag(123));
    let substrates = [
        CardSubstrate::Components {
            definition,
            components: std::sync::Arc::new(vec![7]),
            arrangement: ComponentArrangement::Single { component: 7 },
        },
        CardSubstrate::Components {
            definition,
            components: std::sync::Arc::new(vec![7, 2]),
            arrangement: ComponentArrangement::Merged { top: 2 },
        },
        CardSubstrate::Components {
            definition,
            components: std::sync::Arc::new(vec![7, 2]),
            arrangement: ComponentArrangement::Melded { result: definition },
        },
        CardSubstrate::Token {
            definition: vizier_content_magic::TokenDefId::from_index(0),
            owner: PlayerId(2),
            created_by: 6,
            creation_colors: None,
            creation_x: None,
        },
        CardSubstrate::Virtual {
            definition,
            owner: PlayerId(2),
            kind: VirtualObjectKind::SpellCopy,
            created_by: 3,
        },
        CardSubstrate::Virtual {
            definition,
            owner: PlayerId(2),
            kind: VirtualObjectKind::Conjured,
            created_by: 3,
        },
        CardSubstrate::Virtual {
            definition,
            owner: PlayerId(2),
            kind: VirtualObjectKind::RulesCreated,
            created_by: 3,
        },
    ];
    for substrate in substrates {
        for present in [false, true] {
            let value: CardLikeRepresentation<u32, u32, u32, u32> = CardLikeRepresentation {
                substrate: substrate.clone(),
                face: face.clone(),
                copy: present.then(|| {
                    Box::new(CopyState {
                        copiable: native.copy.as_ref().unwrap().copiable.clone(),
                        copied_from: 6,
                        creator: None,
                        established_at: 9,
                        beneath: Vec::new(),
                        other_face: None,
                        other_face_nonmodal: false,
                    })
                }),
            };
            let before = value.clone();
            let map = |id: &u32| Ok::<_, ()>(u64::from(*id) + 100);
            let mapped = value.try_map_references(map, map, map, map).unwrap();
            assert_eq!(mapped.face, value.face);
            let back = |id: &u64| u32::try_from(*id - 100).map_err(|_| ());
            assert_eq!(
                mapped.try_map_references(back, back, back, back).unwrap(),
                value
            );
            if present {
                assert!(
                    value
                        .try_map_references(map, map, |_| Err::<u64, _>(()), map)
                        .is_err()
                );
            }
            assert_eq!(value, before);
        }
    }
}

#[test]
fn semantic_representation_keeps_departed_token_kind_and_creator() {
    let position = initial(&["The Hive", "Lightning Bolt", "Unsummon"]);
    let position = resolve(&cast(&position, "The Hive"));
    let hive = handle(&position, "The Hive", ZoneKind::Battlefield);
    let position = resolve(&action(
        &position,
        SimulationActionKind::ActivateAbility {
            source: hive,
            ordinal: 0,
        },
    ));
    let engine = &position.position.engine;
    let token = *engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .find(|object| {
            engine
                .rules_query()
                .object(**object)
                .unwrap()
                .representation
                .card_like()
                .is_some_and(|value| matches!(value.substrate, CardSubstrate::Token { .. }))
        })
        .unwrap();
    // The search context binds a token like any other permanent now: its
    // definition is a public typed fact, so it orders a handle as well as a
    // printed card does, and refusing it cost the whole board rather than
    // the token. Both the enumeration and the root-action validation read
    // the same ordering, and the WASM search is this code compiled, so there
    // is no second implementation for the numbering to drift from.
    assert!(Context::from_engine(engine, &BTreeMap::new(), PlayerId(1)).is_ok());
    let token_handle = position
        .context(PlayerId(1))
        .unwrap()
        .bound_object(token)
        .unwrap();
    let position = choose_target(
        &cast(&position, "Lightning Bolt"),
        SimulationTarget::Card(token_handle),
    );
    let position = resolve(&choose_target(
        &cast(&position, "Unsummon"),
        SimulationTarget::Card(token_handle),
    ));
    assert!(
        position
            .position
            .engine
            .rules_query()
            .object(token)
            .is_none()
    );
    for viewer in [PlayerId(1), PlayerId(2)] {
        let graph = position.references(viewer).unwrap();
        assert_eq!(graph.snapshots.len(), 1);
        assert_eq!(graph.snapshots[0].representation.card_definition(), None);
        let CardSubstrate::Token {
            owner, created_by, ..
        } = graph.snapshots[0].representation.known().unwrap().substrate
        else {
            panic!("token");
        };
        assert_eq!(owner, PlayerId(1));
        let SemanticObjectReference::Present(creator) = created_by else {
            panic!("live creator");
        };
        let creator = position.context(viewer).unwrap().object(creator).unwrap();
        assert_eq!(
            position.position.engine.card_definition(creator),
            position.position.engine.pack.id_for_name("The Hive")
        );
        assert!(
            graph.snapshots[0]
                .representation
                .known()
                .unwrap()
                .components()
                .is_empty()
        );
    }
    assert!(
        resolve(&position)
            .observe(PlayerId(1))
            .unwrap()
            .stack
            .is_empty()
    );
}

#[test]
fn semantic_representation_component_handles_are_local_and_bounded() {
    use crate::game::analysis::{
        semantic_costs::PaymentEvents, semantic_history::History, semantic_representation,
    };
    use crate::state::CardComponentId;
    let position = original(false);
    let engine = &position.position.engine;
    let mut value = engine
        .rules_query()
        .last_known(snapshot(engine))
        .unwrap()
        .object
        .representation
        .card_like()
        .unwrap()
        .clone();
    value.copy = None;
    let export = |value: &crate::state::CardLikeRepresentation| {
        semantic_representation::export(
            engine,
            value,
            false,
            &mut History::new(engine).unwrap(),
            &mut PaymentEvents::new(engine.state.next_event),
            |_| Err(SimulationError::IncompleteKnowledge),
        )
    };
    let baseline = export(&value).unwrap();
    let CardSubstrate::Components {
        components,
        arrangement,
        ..
    } = &mut value.substrate
    else {
        panic!("components");
    };
    *components = std::sync::Arc::new(vec![CardComponentId::from_index(99_999)]);
    *arrangement = ComponentArrangement::Single {
        component: components[0],
    };
    assert_eq!(export(&value).unwrap(), baseline);
    let CardSubstrate::Components {
        components,
        arrangement,
        ..
    } = &mut value.substrate
    else {
        panic!("components");
    };
    *components = std::sync::Arc::new((0..1024).map(CardComponentId::from_index).collect());
    *arrangement = ComponentArrangement::Merged {
        top: components[100],
    };
    let mapped = export(&value).unwrap();
    assert_eq!(mapped.components().len(), 1024);
    let CardSubstrate::Components {
        components,
        arrangement,
        ..
    } = mapped.substrate
    else {
        panic!("components");
    };
    assert_eq!(
        arrangement,
        ComponentArrangement::Merged {
            top: components[100]
        }
    );
    let CardSubstrate::Components { components, .. } = &mut value.substrate else {
        panic!("components");
    };
    std::sync::Arc::make_mut(components).push(CardComponentId::from_index(1024));
    assert_eq!(export(&value), Err(SimulationError::WorkBudget));
}

#[test]
fn semantic_live_copy_retains_template_capture_after_template_departure() {
    let mut position = initial(&["Clone", "Prodigal Sorcerer", "Giant Growth", "Unsummon"]);
    position = resolve(&cast(&position, "Prodigal Sorcerer"));
    position = resolve(&targeted(&position, "Giant Growth", "Prodigal Sorcerer"));
    position = resolve(&cast(&position, "Clone"));
    let template = handle(&position, "Prodigal Sorcerer", ZoneKind::Battlefield);
    position = answer(&position, SemanticDecisionKind::Object(template));
    let clone = handle(&position, "Clone", ZoneKind::Battlefield);
    let graph = position.references(PlayerId(1)).unwrap();
    let row = graph
        .battlefield
        .iter()
        .find(|row| row.handle == clone)
        .unwrap();
    assert_eq!(row.characteristics.power, Some(1.into()));
    assert!(row.representation.known().unwrap().copy.is_some());
    position = resolve(&targeted(&position, "Unsummon", "Prodigal Sorcerer"));
    let graph = position.references(PlayerId(1)).unwrap();
    assert_eq!(graph.battlefield.len(), 1);
    assert_eq!(graph.snapshots.len(), 1);
    assert_eq!(graph.snapshots[0].characteristics.power, Some(4.into()));
    assert_eq!(graph.battlefield[0].characteristics.power, Some(1.into()));
}
