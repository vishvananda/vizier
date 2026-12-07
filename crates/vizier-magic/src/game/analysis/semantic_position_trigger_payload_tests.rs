use super::scalars::{action, answer};
use super::*;
use crate::game::analysis::{semantic_references, simulation_actions::Context};
use crate::recipient::{CURSOR_SCHEMA, ObservationCursor, Position, StreamScope};
use crate::state::{
    AbilityInstanceId, ObjectReference, StackAbilityKind, StackAbilityState, TypedValue,
};
use crate::{
    LocalTriggeredAnnouncement, RecipientPaymentFacts, SemanticDecisionKind, SemanticLocation,
    SemanticObjectReference, SemanticRegionHandle, SemanticTriggerCapture, SimulationActionKind,
    SimulationTarget, ViewerProjection,
};
use vizier_core::Hash256;

fn resolve(position: &SemanticPosition) -> SemanticPosition {
    action(
        &action(position, SimulationActionKind::Pass),
        SimulationActionKind::Pass,
    )
}

fn local(ability: &StackAbilityState, instance: u64) -> LocalTriggeredAnnouncement {
    let StackAbilityKind::Triggered { trigger } = ability.kind else {
        panic!("trigger");
    };
    LocalTriggeredAnnouncement {
        source: ability.source.clone(),
        choices: ability.choices.clone(),
        cost: ability.activation_cost.clone(),
        payment: ability.payment.clone(),
        instance: AbilityInstanceId(instance),
        trigger,
        created_by: ability.created_by,
        allow_unselected_modes: false,
    }
}

fn reconstructed(position: &SemanticPosition) -> SemanticPosition {
    let graph = position.references(PlayerId(1)).unwrap();
    let mut engine = (*position.position.engine).clone();
    for (i, entry) in graph.stack.iter().enumerate() {
        let object = position
            .context(PlayerId(1))
            .unwrap()
            .object(entry.object)
            .unwrap();
        let ObjectRole::StackAbility(ability) = &engine.rules_query().object(object).unwrap().role
        else {
            panic!("ability");
        };
        let payload = entry.references.triggered.as_ref().unwrap();
        // Explicit fixture-local correspondence, not a live-state root importer.
        let bindings = payload
            .captures
            .iter()
            .zip(&ability.captured)
            .filter_map(|(fact, value)| match (fact, value) {
                (SemanticTriggerCapture::Object(handle), TypedValue::Object(reference)) => {
                    Some((*handle, reference.clone()))
                }
                _ => None,
            })
            .collect::<Vec<_>>();
        let mapped = payload
            .reconstruct(&engine, local(ability, 10_000 + i as u64), |reference| {
                bindings
                    .iter()
                    .find(|(fact, _)| fact == reference)
                    .map(|(_, value)| value.clone())
                    .ok_or(crate::SimulationError::IncompleteKnowledge)
            })
            .unwrap();
        assert_eq!(mapped.captured, ability.captured);
        assert_eq!(mapped.program, ability.program);
        let replacement = crate::game::stack_object::ability(&engine.state, object, mapped);
        *engine.state.objects_mut().get_mut(object).unwrap() = replacement;
    }
    vizier_core::ValidateDomain::validate(&engine.state).unwrap();
    crate::state::validate_pinned_content(&engine.state, &engine.pack).unwrap();
    HypotheticalPosition::new(engine, 98, BTreeMap::new())
        .into_semantic_position()
        .unwrap()
}

#[test]
fn semantic_trigger_payload_reconstructs_real_upkeep_player_captures() {
    let initial = super::triggers::initial(1);
    let original = answer(
        &initial,
        initial.pending_answers(1).unwrap().choices.remove(0).kind,
    );
    for entry in original.references(PlayerId(1)).unwrap().stack {
        assert_eq!(
            entry.references.triggered.unwrap().captures,
            vec![SemanticTriggerCapture::Player(PlayerId(1))]
        );
    }
    for mut position in [reconstructed(&original), original] {
        for _ in 0..24 {
            if position.observe(PlayerId(1)).unwrap().stack.is_empty() {
                break;
            }
            if let Ok(domain) = position.pending_answers(1)
                && let Some(choice) = domain.choices.first()
            {
                position = answer(&position, choice.kind.clone());
            } else {
                position = action(&position, SimulationActionKind::Pass);
            }
        }
        assert!(position.observe(PlayerId(1)).unwrap().stack.is_empty());
        assert_eq!(
            position
                .position
                .engine
                .player(PlayerId(1))
                .unwrap()
                .life
                .get(),
            20
        );
    }
}

pub(super) fn handle(position: &SemanticPosition, name: &str, zone: ZoneKind) -> AnalysisHandle {
    let engine = &position.position.engine;
    let definition = engine.pack.id_for_name(name).unwrap();
    let object = engine
        .objects_in(engine.location(zone, (zone != ZoneKind::Battlefield).then_some(PlayerId(1))))
        .iter()
        .find(|id| engine.card_definition(**id) == Some(definition))
        .unwrap_or_else(|| panic!("missing {name} in {zone:?}"));
    position
        .context(PlayerId(1))
        .unwrap()
        .bound_object(*object)
        .unwrap()
}

pub(super) fn subject(departed: bool) -> SemanticPosition {
    let pack = CardPack::from_json_lines(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/cards/vertical-slice.jsonl"
    )))
    .unwrap();
    let deck = [
        "Soul Warden",
        "Grizzly Bears",
        "Lightning Bolt",
        "Forest",
        "Forest",
    ]
    .map(|name| pack.id_for_name(name).unwrap())
    .to_vec();
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId([98; 16]),
        [98; 32],
        pack,
        [(PlayerId(1), deck.clone()), (PlayerId(2), deck)],
        5,
    )
    .unwrap();
    let game = engine.state.root_game;
    engine
        .state
        .instances
        .get_mut(game)
        .unwrap()
        .players
        .get_mut(&PlayerId(1))
        .unwrap()
        .unlimited_mana = true;
    engine.initial_state = crate::game::share_state(engine.state.clone());
    let mut position = HypotheticalPosition::new(engine, 98, BTreeMap::new())
        .into_semantic_position()
        .unwrap();
    for name in ["Soul Warden", "Grizzly Bears"] {
        let source = handle(&position, name, ZoneKind::Hand);
        position = resolve(&action(&position, SimulationActionKind::Cast(source)));
    }
    if !departed {
        return position;
    }
    let bolt = handle(&position, "Lightning Bolt", ZoneKind::Hand);
    let bears = handle(&position, "Grizzly Bears", ZoneKind::Battlefield);
    position = action(&position, SimulationActionKind::Cast(bolt));
    let group = position
        .observe(PlayerId(1))
        .unwrap()
        .decision
        .as_ref()
        .unwrap()
        .groups[0]
        .id;
    position = answer(
        &position,
        SemanticDecisionKind::Targets(vec![crate::SemanticTargetGroup {
            group_id: group,
            targets: vec![SimulationTarget::Card(bears)],
            divisions: vec![],
        }]),
    );
    resolve(&position)
}

#[test]
fn semantic_trigger_payload_keeps_a_real_departed_subject_and_resolves() {
    let original = subject(true);
    let graph = original.references(PlayerId(1)).unwrap();
    assert!(matches!(
        graph.stack[0]
            .references
            .triggered
            .as_ref()
            .unwrap()
            .captures
            .as_slice(),
        [SemanticTriggerCapture::Object(
            SemanticObjectReference::Snapshot(_)
        )]
    ));
    for position in [&original, &reconstructed(&original)] {
        let resolved = resolve(position);
        assert_eq!(
            resolved
                .position
                .engine
                .player(PlayerId(1))
                .unwrap()
                .life
                .get(),
            21
        );
        assert!(resolved.observe(PlayerId(1)).unwrap().stack.is_empty());
    }
    let mut hidden = (*original.position.engine).clone();
    let object = hidden.objects_in(hidden.location(ZoneKind::Stack, None))[0];
    let ObjectRole::StackAbility(ability) = &hidden.rules_query().object(object).unwrap().role
    else {
        panic!("ability");
    };
    let [TypedValue::Object(ObjectReference::LastKnown(id))] = &ability.captured[..] else {
        panic!("snapshot");
    };
    let id = *id;
    std::sync::Arc::make_mut(&mut hidden.state.last_known).edit(id, |snapshot| {
        snapshot.visibility = crate::state::VisibilityScope::Private;
    });
    assert!(hidden.semantic_reference_graph(PlayerId(1)).is_err());
}

#[test]
fn sparse_cost_root_preserves_a_trigger_with_a_departed_subject_capture() {
    let original = subject(true);
    let mut engine = (*original.position.engine).clone();
    // The shared trigger fixture uses a test-only mana override to reach this
    // position. Cost roots reject that override, which no longer affects it.
    let game = engine.state.root_game;
    engine
        .state
        .instances
        .get_mut(game)
        .unwrap()
        .players
        .get_mut(&PlayerId(1))
        .unwrap()
        .unlimited_mana = false;
    let viewer = PlayerId(1);
    let cursor = ObservationCursor::new(
        StreamScope {
            session: engine.match_id().0,
            recipient: viewer,
            rules: engine.card_pack().ruleset().hash(),
            content: engine.card_pack().canonical_hash(),
            schema: CURSOR_SCHEMA,
        },
        Position {
            sequence: 0,
            digest: Hash256::ZERO,
        },
    )
    .unwrap();
    let view = engine
        .player_view(
            &mut ViewerProjection::for_player_view(viewer, 7),
            cursor,
            |player, kind| {
                Some(SemanticLocation {
                    region: SemanticRegionHandle(u64::from(player.0) * 10 + kind as u64 + 1),
                    container: None,
                })
            },
        )
        .unwrap();
    let recipient = view.recipient();
    let graph = recipient.graph();
    assert!(
        graph
            .stack
            .iter()
            .any(|entry| entry
                .references
                .triggered
                .as_ref()
                .is_some_and(|trigger| trigger.captures.iter().any(|capture| matches!(
                    capture,
                    SemanticTriggerCapture::Object(SemanticObjectReference::Snapshot(_))
                ))))
    );
    let facts = RecipientPaymentFacts::from_view(
        engine.card_pack(),
        graph,
        recipient.knowledge(),
        recipient.rights(),
    )
    .unwrap();
    let (root, bindings) = MagicEngine::from_payment_facts_with_bindings(
        MatchId([99; 16]),
        [99; 32],
        engine.card_pack().clone(),
        graph,
        &facts,
    )
    .expect("sparse cost root with departed trigger capture");
    let (context, _) = Context::semantic_seed(&root, &bindings, viewer).unwrap();
    let reexport = semantic_references::export(&root, &context).unwrap();
    assert_eq!(
        reexport.stack[0].references.triggered,
        graph.stack[0].references.triggered,
    );
    assert_eq!(reexport.snapshots.len(), graph.snapshots.len());
    assert_eq!(
        reexport.snapshots[0].characteristics,
        graph.snapshots[0].characteristics
    );
    assert_eq!(reexport.rules_history, graph.rules_history);
}

#[test]
fn semantic_trigger_payload_rejects_unexplained_and_excessive_captures() {
    let initial = super::triggers::initial(1);
    let original = answer(
        &initial,
        initial.pending_answers(1).unwrap().choices.remove(0).kind,
    );
    let object = original
        .position
        .engine
        .objects_in(original.position.engine.location(ZoneKind::Stack, None))[0];
    for values in [
        vec![],
        vec![TypedValue::Integer(99.into())],
        vec![TypedValue::Player(PlayerId(99))],
        vec![TypedValue::Player(PlayerId(1)); 65],
    ] {
        let mut engine = (*original.position.engine).clone();
        let ObjectRole::StackAbility(ability) =
            &mut engine.state.objects_mut().get_mut(object).unwrap().role
        else {
            panic!("ability");
        };
        ability.captured = values;
        assert!(engine.semantic_reference_graph(PlayerId(1)).is_err());
    }
    let graph = original.references(PlayerId(1)).unwrap();
    let ObjectRole::StackAbility(ability) = &original
        .position
        .engine
        .rules_query()
        .object(object)
        .unwrap()
        .role
    else {
        panic!("ability");
    };
    let mut corrupted = (*original.position.engine).clone();
    let ObjectRole::StackAbility(changed) =
        &mut corrupted.state.objects_mut().get_mut(object).unwrap().role
    else {
        panic!("ability");
    };
    changed.program = vizier_content_magic::ProgramId::from_index(u32::MAX);
    assert_eq!(
        corrupted.semantic_reference_graph(PlayerId(1)).unwrap_err(),
        crate::SimulationError::IncompleteKnowledge
    );
    let mut excessive = graph.stack[0].references.triggered.clone().unwrap();
    excessive.captures =
        vec![
            SemanticTriggerCapture::Object(SemanticObjectReference::Present(AnalysisHandle(999)));
            65
        ];
    assert_eq!(
        excessive
            .reconstruct(
                &original.position.engine,
                local(ability, 10_001),
                |_| panic!("must bound before binding")
            )
            .unwrap_err(),
        crate::SimulationError::WorkBudget
    );
    for invalid in 0..3 {
        let mut bindings = local(ability, 10_001);
        match invalid {
            0 => bindings.trigger = crate::state::TriggerId(0),
            1 => bindings.created_by = vizier_core::EventSeq(u64::MAX),
            _ => bindings.source = ObjectReference::Live(ObjectId::from_parts(u32::MAX, 1)),
        }
        assert!(
            graph.stack[0]
                .references
                .triggered
                .as_ref()
                .unwrap()
                .reconstruct(&original.position.engine, bindings, |_| Err(
                    crate::SimulationError::IncompleteKnowledge
                ))
                .is_err()
        );
    }
    let mut facts = graph.stack[0].references.triggered.clone().unwrap();
    facts.cardpack_hash = vizier_core::Hash256([0; 32]);
    assert!(
        facts
            .reconstruct(&original.position.engine, local(ability, 10_001), |_| Err(
                crate::SimulationError::IncompleteKnowledge
            ))
            .is_err()
    );
}
