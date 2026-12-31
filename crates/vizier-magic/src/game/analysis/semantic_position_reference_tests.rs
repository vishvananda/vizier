use super::scalars::{action, answer};
use super::*;
use crate::state::{DamageState, PermanentState};
use crate::{
    SemanticDecisionKind, SemanticObjectReference, SemanticReferenceTarget, SemanticTargetGroup,
    SimulationActionKind, SimulationTarget,
};

const SORCERER: &str = "5e961d15-5972-4e4b-9385-1cd7cd7c6bbe";
const UNSUMMON: &str = "837182db-1bf3-4a2c-bd01-1af9d9873561";

fn initial(churn: bool) -> SemanticPosition {
    initial_with_growth(churn, false)
}

pub(super) fn initial_with_growth(churn: bool, growth: bool) -> SemanticPosition {
    HypotheticalPosition::new(
        setup_with_growth(churn, growth).finish().unwrap(),
        78,
        BTreeMap::new(),
    )
    .into_semantic_position()
    .unwrap()
}

pub(super) fn setup_with_growth(
    churn: bool,
    growth: bool,
) -> crate::game::semantic_setup::SemanticSetup {
    let pack = CardPack::from_json_lines(if growth {
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/analysis/historical-characteristics.jsonl"
        ))
    } else {
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/analysis/reference-closure.jsonl"
        ))
    })
    .unwrap();
    let sorcerer = pack.id_for_oracle(SORCERER).unwrap();
    let unsummon = pack.id_for_oracle(UNSUMMON).unwrap();
    let island = pack
        .id_for_oracle("b2c6aa39-2d2a-459c-a555-fb48ba993373")
        .unwrap();
    let mut deck = vec![sorcerer, island, island, island, island, island];
    if growth {
        deck.push(pack.id_for_name("Giant Growth").unwrap());
    }
    let mut engine = MagicEngine::new(
        MatchId([78; 16]),
        [78; 32],
        pack,
        [
            (PlayerId(1), deck),
            (
                PlayerId(2),
                vec![unsummon, island, island, island, sorcerer, island],
            ),
        ],
    )
    .unwrap();
    if growth {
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
    }
    let mut setup = crate::game::semantic_setup::SemanticSetup::new(engine).unwrap();
    if churn {
        // Alter only a hidden object's allocation and snapshot history.
        let engine = setup.engine();
        let location = engine.location(ZoneKind::Library, Some(PlayerId(2)));
        let object = *engine
            .objects_in(location)
            .iter()
            .find(|object| engine.card_definition(**object) == Some(sorcerer))
            .unwrap();
        let batch = engine
            .zone_batch(&[ZoneChangeRequest::move_to(
                object,
                engine.state.active_game_id(),
                location,
                RegionPlacement::Bottom,
                ObjectRole::ZoneCard,
            )])
            .unwrap();
        setup
            .stage(vec![MagicEventKind::ZoneChanged(batch)])
            .unwrap();
    }
    let engine = setup.engine();
    let mut requests = [PlayerId(1), PlayerId(2)]
        .into_iter()
        .flat_map(|player| {
            engine
                .objects_in(engine.location(ZoneKind::Library, Some(player)))
                .iter()
                .copied()
                .filter(move |object| {
                    engine.card_definition(*object) == Some(island)
                        || (player == PlayerId(1)
                            && engine.card_definition(*object) == Some(sorcerer))
                })
                .map(move |object| (player, object))
        })
        .map(|(player, object)| {
            ZoneChangeRequest::move_to(
                object,
                engine.state.active_game_id(),
                engine.location(ZoneKind::Battlefield, None),
                RegionPlacement::Top,
                ObjectRole::Permanent(PermanentState {
                    base_controller: player,
                    controlled_since: engine.active_flow().turn.started_at,
                    tapped: false,
                    // Preexisting battlefield facts must not depend on the optional
                    // private library churn above. Preserve the same public
                    // relationship to turn start in both fixtures.
                    tap_state_epoch: engine.active_flow().turn.started_at,
                    phased_out: false,
                    damage: DamageState {
                        marked: 0.into(),
                        deathtouch_sources: Vec::new(),
                        last_marked_at: None,
                    },
                    battlefield_timestamp: engine.active_flow().turn.started_at,
                    last_declared_attacker_turn: None,
                }),
            )
        })
        .collect::<Vec<_>>();
    let spell = *engine
        .objects_in(engine.location(ZoneKind::Library, Some(PlayerId(2))))
        .iter()
        .find(|object| engine.card_definition(**object) == Some(unsummon))
        .unwrap();
    requests.push(ZoneChangeRequest::move_to(
        spell,
        engine.state.active_game_id(),
        engine.location(ZoneKind::Hand, Some(PlayerId(2))),
        RegionPlacement::Top,
        ObjectRole::ZoneCard,
    ));
    if growth {
        let definition = engine.pack.id_for_name("Giant Growth").unwrap();
        let object = *engine
            .objects_in(engine.location(ZoneKind::Library, Some(PlayerId(1))))
            .iter()
            .find(|id| engine.card_definition(**id) == Some(definition))
            .unwrap();
        requests.push(ZoneChangeRequest::move_to(
            object,
            engine.state.active_game_id(),
            engine.location(ZoneKind::Hand, Some(PlayerId(1))),
            RegionPlacement::Top,
            ObjectRole::ZoneCard,
        ));
    }
    let batch = engine.zone_batch(&requests).unwrap();
    setup
        .stage(vec![MagicEventKind::ZoneChanged(batch)])
        .unwrap();
    setup
}

pub(super) fn choose_target(
    position: &SemanticPosition,
    target: SimulationTarget,
) -> SemanticPosition {
    let group_id = position
        .observe(position.actor())
        .unwrap()
        .decision
        .as_ref()
        .unwrap()
        .groups[0]
        .id;
    answer(
        position,
        SemanticDecisionKind::Targets(vec![SemanticTargetGroup {
            group_id,
            targets: vec![target],
            divisions: vec![],
        }]),
    )
}

fn pay(mut position: SemanticPosition) -> SemanticPosition {
    for _ in 0..8 {
        if position
            .observe(position.actor())
            .unwrap()
            .payment
            .is_none()
        {
            return position;
        }
        position = super::pay_whole(&position);
    }
    panic!("payment did not complete")
}

pub(super) fn bounced(self_target: bool, churn: bool) -> SemanticPosition {
    bounce_from(&initial(churn), self_target)
}

pub(super) fn bounce_from(position: &SemanticPosition, self_target: bool) -> SemanticPosition {
    let context = position.context(PlayerId(1)).unwrap();
    let sorcerer = position
        .position
        .engine
        .pack
        .id_for_oracle(SORCERER)
        .unwrap();
    let source = context
        .view
        .battlefield
        .iter()
        .find(|card| card.definition == crate::VisiblePermanentDefinition::Card(sorcerer))
        .unwrap();
    let source = context.handle(source.handle).unwrap();
    let position = action(
        position,
        SimulationActionKind::ActivateAbility { source, ordinal: 0 },
    );
    let position = choose_target(
        &position,
        if self_target {
            SimulationTarget::Card(source)
        } else {
            SimulationTarget::Player(PlayerId(2))
        },
    );
    let position = action(&position, SimulationActionKind::Pass);
    assert_eq!(position.actor(), PlayerId(2));
    let context = position.context(PlayerId(2)).unwrap();
    let own_source = context
        .view
        .battlefield
        .iter()
        .find(|card| card.definition == crate::VisiblePermanentDefinition::Card(sorcerer))
        .unwrap();
    let own_source = context.handle(own_source.handle).unwrap();
    let spell = hand(context)[0];
    let position = action(&position, SimulationActionKind::Cast(spell));
    let position = pay(choose_target(&position, SimulationTarget::Card(own_source)));
    let position = action(&position, SimulationActionKind::Pass);
    action(&position, SimulationActionKind::Pass)
}

#[test]
fn semantic_reference_graph_keeps_departed_source_without_hidden_successor_link() {
    let position = bounced(false, false);
    let before = position.position.engine.serialization_record();
    for viewer in [PlayerId(1), PlayerId(2)] {
        let graph = position.references(viewer).unwrap();
        assert_eq!(
            graph.cardpack_hash,
            position.position.engine.pack.canonical_hash()
        );
        assert_eq!(graph.stack.len(), 1);
        assert_eq!(graph.snapshots.len(), 1);
        assert_eq!(
            graph.snapshots[0].representation.card_definition().unwrap(),
            position
                .position
                .engine
                .pack
                .id_for_oracle(SORCERER)
                .unwrap()
        );
        assert_eq!(graph.snapshots[0].owner, PlayerId(1));
        assert_eq!(
            graph.stack[0].references.source,
            Some(SemanticObjectReference::Snapshot(graph.snapshots[0].handle))
        );
        assert_eq!(
            graph.stack[0].references.target_groups,
            vec![vec![SemanticReferenceTarget::Player(PlayerId(2))]]
        );
        assert!(graph.snapshots[0].references.source.is_none());
        assert!(graph.snapshots[0].references.target_groups.is_empty());
    }
    assert_eq!(hand(position.context(PlayerId(1)).unwrap()).len(), 1);
    assert!(
        position
            .observe(PlayerId(2))
            .unwrap()
            .zones
            .iter()
            .filter(|zone| zone.kind == ZoneKind::Hand && zone.owner == Some(PlayerId(1)))
            .all(|zone| zone.cards.is_empty())
    );
    let next = action(&position, SimulationActionKind::Pass);
    let next = action(&next, SimulationActionKind::Pass);
    assert_eq!(
        next.position.engine.player(PlayerId(2)).unwrap().life.get(),
        19
    );
    assert!(next.references(PlayerId(1)).unwrap().snapshots.is_empty());
    assert_eq!(position.position.engine.serialization_record(), before);
}

#[test]
fn bounced_source_in_own_hand_is_a_retained_snapshot_successor() {
    use crate::recipient::{CURSOR_SCHEMA, ObservationCursor, Position, StreamScope};
    use crate::{SemanticLocation, SemanticRegionHandle, ViewerProjection, sample_root_hypothesis};
    use vizier_core::Hash256;

    let position = bounced(false, false);
    let engine = &position.position.engine;
    let viewer = PlayerId(1);
    let scope = StreamScope {
        session: engine.match_id().0,
        recipient: viewer,
        rules: engine.card_pack().ruleset().hash(),
        content: engine.card_pack().canonical_hash(),
        schema: CURSOR_SCHEMA,
    };
    let cursor = ObservationCursor::new(
        scope,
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
        .expect("player view with bounced source");
    let graph = view.recipient().graph();
    assert_eq!(graph.snapshots.len(), 1);
    assert_eq!(graph.recipient_hand.len(), 1);
    let pack = engine.card_pack();
    let sorcerer = pack.id_for_oracle(SORCERER).unwrap();
    let unsummon = pack.id_for_oracle(UNSUMMON).unwrap();
    let island = pack
        .id_for_oracle("b2c6aa39-2d2a-459c-a555-fb48ba993373")
        .unwrap();
    let decks = BTreeMap::from([
        (
            PlayerId(1),
            vec![sorcerer, island, island, island, island, island],
        ),
        (
            PlayerId(2),
            vec![unsummon, island, island, island, sorcerer, island],
        ),
    ]);
    let hypothesis = sample_root_hypothesis(
        pack,
        graph,
        view.recipient().knowledge(),
        view.recipient().rights(),
        &decks,
        [78; 32],
    )
    .expect("sample bounced source");
    assert_eq!(
        hypothesis.successors[&graph.snapshots[0].handle],
        graph.recipient_hand[0].handle
    );
    MagicEngine::from_semantic_graph(
        MatchId([79; 16]),
        [78; 32],
        pack.clone(),
        graph,
        &hypothesis,
    )
    .expect("restore bounced source in hand");
}

#[test]
fn semantic_reference_graph_shares_source_target_incarnation_and_ignores_private_history() {
    let first = bounced(true, false);
    let twin = bounced(true, true);
    assert_ne!(
        first.position.engine.state.canonical_hash(),
        twin.position.engine.state.canonical_hash()
    );
    for viewer in [PlayerId(1), PlayerId(2)] {
        // Fresh exports use canonical snapshot bindings, not this session's past
        // allocation or presentation handles.
        let graph = first
            .position
            .engine
            .semantic_reference_graph(viewer)
            .unwrap();
        assert_eq!(
            graph,
            twin.position
                .engine
                .semantic_reference_graph(viewer)
                .unwrap()
        );
        assert_eq!(graph.snapshots.len(), 1);
        let source = graph.stack[0].references.source.unwrap();
        assert_eq!(
            graph.stack[0].references.target_groups,
            vec![vec![SemanticReferenceTarget::Object(source)]]
        );
    }
    let next = action(&first, SimulationActionKind::Pass);
    let next = action(&next, SimulationActionKind::Pass);
    assert!(next.observe(PlayerId(1)).unwrap().stack.is_empty());
    assert_eq!(hand(next.context(PlayerId(1)).unwrap()).len(), 1);
    assert_eq!(
        next.position.engine.player(PlayerId(1)).unwrap().life.get(),
        20
    );
}

#[test]
fn semantic_reference_graph_rejects_unpermitted_past_and_invalid_viewer() {
    let position = bounced(false, false);
    assert!(
        position
            .position
            .engine
            .semantic_reference_graph(PlayerId(99))
            .is_err()
    );
    let mut engine = (*position.position.engine).clone();
    let object = engine.objects_in(engine.location(ZoneKind::Stack, None))[0];
    let ObjectRole::StackAbility(ability) = &engine.rules_query().object(object).unwrap().role
    else {
        panic!("ability")
    };
    let crate::state::ObjectReference::LastKnown(id) = ability.source else {
        panic!("departed")
    };
    std::sync::Arc::make_mut(&mut engine.state.last_known).edit(id, |snapshot| {
        snapshot.visibility = crate::state::VisibilityScope::Private;
    });
    assert!(engine.semantic_reference_graph(PlayerId(1)).is_err());
}

#[test]
fn semantic_reference_graph_preserves_groups_and_scopes_an_ordered_selection() {
    // Perturb the typed announcement to test reference mapping independently of
    // this fixture's one-target program. This is not an executable card claim.
    let position = bounced(true, false);
    let mut engine = (*position.position.engine).clone();
    let object = engine.objects_in(engine.location(ZoneKind::Stack, None))[0];
    let ObjectRole::StackAbility(ability) =
        &mut engine.state.objects_mut().get_mut(object).unwrap().role
    else {
        panic!("ability")
    };
    let mut group = ability.choices.target_groups[0].clone();
    group
        .targets
        .push(crate::state::TargetRef::Player(PlayerId(1)));
    group.targets.push(group.targets[0].clone());
    ability.choices.target_groups = vec![group.clone(), group];
    ability.choices.target_groups[1].occurrence = crate::state::TargetOccurrenceId(999);
    let graph = engine.semantic_reference_graph(PlayerId(1)).unwrap();
    let source = graph.stack[0].references.source.unwrap();
    let expected = vec![
        SemanticReferenceTarget::Object(source),
        SemanticReferenceTarget::Player(PlayerId(1)),
        SemanticReferenceTarget::Object(source),
    ];
    assert_eq!(
        graph.stack[0].references.target_groups,
        vec![expected.clone(), expected]
    );
    assert_eq!(graph.snapshots.len(), 1);
    let ObjectRole::StackAbility(ability) =
        &mut engine.state.objects_mut().get_mut(object).unwrap().role
    else {
        panic!("ability")
    };
    // A selection that is not a declared target goes to the player who made
    // it and to nobody else. A stack object's locked choices are the
    // additional costs its announcer paid, so the controller is the player
    // the engine asked; every other recipient would have to infer the
    // selection's visibility from its objects being visible, which does not
    // follow.
    let controller = ability.controller;
    let source = ability.source.clone();
    ability.choices.ordered_objects.push(source);
    let graph = engine.semantic_reference_graph(controller).unwrap();
    assert_eq!(
        graph.stack[0].references.ordered,
        vec![SemanticReferenceTarget::Object(
            graph.stack[0].references.source.unwrap()
        )]
    );
    let other = engine
        .rules_query()
        .active_game()
        .player_ring
        .iter()
        .copied()
        .find(|player| *player != controller)
        .expect("a second seat");
    assert!(matches!(
        engine.semantic_reference_graph(other),
        Err(SimulationError::IncompleteKnowledge)
    ));
    let ObjectRole::StackAbility(ability) =
        &mut engine.state.objects_mut().get_mut(object).unwrap().role
    else {
        panic!("ability")
    };
    ability.choices.ordered_objects.clear();
    ability.choices.target_groups = vec![ability.choices.target_groups[0].clone(); 65];
    assert!(matches!(
        engine.semantic_reference_graph(PlayerId(1)),
        Err(SimulationError::WorkBudget)
    ));
    let ObjectRole::StackAbility(ability) =
        &mut engine.state.objects_mut().get_mut(object).unwrap().role
    else {
        panic!("ability")
    };
    ability.choices.target_groups.truncate(1);
    ability.choices.target_groups[0].targets =
        vec![crate::state::TargetRef::Player(PlayerId(1)); 65];
    assert!(matches!(
        engine.semantic_reference_graph(PlayerId(1)),
        Err(SimulationError::WorkBudget)
    ));
}

#[test]
fn semantic_reference_graph_distinguishes_snapshot_from_source_departure() {
    let position = initial(false);
    let context = position.context(PlayerId(1)).unwrap();
    let definition = position
        .position
        .engine
        .pack
        .id_for_oracle(SORCERER)
        .unwrap();
    let source = context
        .view
        .battlefield
        .iter()
        .find(|card| card.definition == crate::VisiblePermanentDefinition::Card(definition))
        .unwrap();
    let source = context.handle(source.handle).unwrap();
    let position = action(
        &position,
        SimulationActionKind::ActivateAbility { source, ordinal: 0 },
    );
    let position = choose_target(&position, SimulationTarget::Player(PlayerId(2)));
    let mut engine = (*position.position.engine).clone();
    let object = position
        .context(PlayerId(1))
        .unwrap()
        .object(source)
        .unwrap();
    // The shared production capture constructor supports a historical source
    // snapshot while the original object remains on the battlefield.
    let id = crate::state::LastKnownId::from_index(
        u32::try_from(engine.state.last_known.len()).unwrap(),
    );
    let snapshot = crate::state::capture_object_information(
        &engine.state,
        engine.pack.catalog(),
        &engine.characteristic_rules,
        engine.state.objects().get(object).unwrap(),
        engine.state.next_event,
        id,
    )
    .unwrap();
    assert_eq!(
        std::sync::Arc::make_mut(&mut engine.state.last_known)
            .insert(snapshot)
            .unwrap(),
        id
    );
    let stack = engine.objects_in(engine.location(ZoneKind::Stack, None))[0];
    let ObjectRole::StackAbility(mut ability) =
        engine.state.objects().get(stack).unwrap().role.clone()
    else {
        panic!("ability")
    };
    ability.source = crate::state::ObjectReference::LastKnown(id);
    let constructed =
        crate::game::stack_object::ability(&engine.state, stack, ability.into_inner());
    *engine.state.objects_mut().get_mut(stack).unwrap() = constructed;
    vizier_core::ValidateDomain::validate(&engine.state).unwrap();
    let graph = engine.semantic_reference_graph(PlayerId(1)).unwrap();
    assert_eq!(graph.snapshots.len(), 1);
    assert_eq!(
        graph.stack[0].references.source,
        Some(SemanticObjectReference::Snapshot(graph.snapshots[0].handle))
    );
    assert!(engine.rules_query().object(object).is_some());
    let position = HypotheticalPosition::new(engine, 79, BTreeMap::new())
        .into_semantic_position()
        .unwrap();
    let position = action(&position, SimulationActionKind::Pass);
    let position = action(&position, SimulationActionKind::Pass);
    assert_eq!(
        position
            .position
            .engine
            .player(PlayerId(2))
            .unwrap()
            .life
            .get(),
        19
    );
    assert!(
        position
            .position
            .engine
            .rules_query()
            .object(object)
            .is_some()
    );
}
