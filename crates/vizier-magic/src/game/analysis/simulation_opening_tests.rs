#[path = "simulation_memory_tests.rs"]
mod memory;

use super::*;

fn opening() -> MagicEngine {
    let pack = CardPack::from_artifact(CARDPACK).unwrap();
    let forest = pack.id_for_oracle(FOREST).unwrap();
    let bears = pack.id_for_oracle(BEARS).unwrap();
    let deck = vec![
        forest, bears, forest, bears, forest, bears, forest, forest, bears,
    ];
    MagicEngine::new_complete_match(
        MatchId([47; 16]),
        [49; 32],
        pack,
        [(PlayerId(1), deck.clone()), (PlayerId(2), deck)],
        3,
    )
    .unwrap()
}

fn imported(live: &MagicEngine, viewer: PlayerId) -> HypotheticalPosition {
    let observation = live.observe_for_simulation(viewer).unwrap();
    let root = ObservedSimulationPosition::import(live.pack.clone(), observation.clone())
        .unwrap_or_else(|error| panic!("{error:?}: {observation:?}"));
    root.materialize(&true_hypothesis(live, viewer, 51))
        .unwrap()
}

fn advance(live: &mut MagicEngine, player: PlayerId, kind: SimulationActionKind, exact: bool) {
    let world = imported(live, player);
    let root = live.simulation_root(player).unwrap();
    let action = SimulationAction { player, kind };
    let dispatched = crate::game::test_support::dispatch(
        &root,
        live,
        &action,
        (
            ActorId(u64::from(player.0)),
            ClientCommandId(10000 + live.state.revision.0),
        ),
    );
    assert!(matches!(
        live.submit_dispatch(dispatched),
        MagicOutcome::Committed(_)
    ));
    let child = apply(&world, &action);
    for viewer in [PlayerId(1), PlayerId(2)] {
        let actual = live.observe_for_simulation(viewer).unwrap();
        let assumed = child.engine.observe_for_simulation(viewer).unwrap();
        if exact {
            assert_eq!(actual, assumed);
        } else {
            // A completed mulligan round draws from an independent hypothesis
            // RNG. Check public round/count semantics, never invent draw parity.
            assert_eq!(actual.timing, assumed.timing);
            assert_eq!(
                actual
                    .players
                    .iter()
                    .map(|player| player.opening_hand)
                    .collect::<Vec<_>>(),
                assumed
                    .players
                    .iter()
                    .map(|player| player.opening_hand)
                    .collect::<Vec<_>>()
            );
        }
    }
}

fn bottoming() -> MagicEngine {
    let mut live = opening();
    advance(&mut live, PlayerId(1), SimulationActionKind::Mulligan, true);
    advance(&mut live, PlayerId(2), SimulationActionKind::Keep, false);
    assert!(live.project(PlayerId(1)).object_group.is_some());
    live
}

#[test]
fn simulation_opening_keep_is_a_real_ordered_decision_before_upkeep() {
    let mut live = opening();
    let world = imported(&live, PlayerId(1));
    let actions = world.legal_actions(16).unwrap();
    assert!(actions.complete);
    assert!(
        actions
            .actions
            .iter()
            .any(|action| action.kind == SimulationActionKind::Keep)
    );
    assert!(
        actions
            .actions
            .iter()
            .any(|action| action.kind == SimulationActionKind::Mulligan)
    );
    advance(&mut live, PlayerId(1), SimulationActionKind::Keep, true);
    advance(&mut live, PlayerId(2), SimulationActionKind::Keep, true);
    assert!(
        live.observe_for_simulation(PlayerId(1))
            .unwrap()
            .players
            .iter()
            .all(|player| player.opening_hand.status == crate::state::OpeningHandStatus::Kept)
    );
    assert_eq!(
        live.active_flow().turn.step,
        Some(crate::state::StepKind::Upkeep)
    );
}

#[test]
fn simulation_opening_bottom_uses_shared_production_resume_without_fake_history() {
    let mut live = bottoming();
    let world = imported(&live, PlayerId(1));
    assert!(world.engine.idempotency.is_empty());
    assert!(world.semantic_pending.is_some());
    let legal = world.legal_actions(32).unwrap();
    assert!(legal.complete);
    assert_eq!(legal.actions.len(), 3);
    let action = legal.actions[0].clone();
    let rejected = SimulationAction {
        player: PlayerId(1),
        kind: SimulationActionKind::SelectCards(vec![AnalysisHandle(u64::MAX)]),
    };
    assert!(world.fork_after(&rejected, 1000).is_err());
    assert!(matches!(
        world.fork_after(&action, 0).unwrap(),
        SimulationTransition::WorkLimit { work_used: 0 }
    ));
    match world.fork_after(&action, 1).unwrap() {
        SimulationTransition::WorkLimit { work_used } => assert!(work_used <= 1),
        SimulationTransition::Illegal { .. } => panic!("the opening action is legal"),
        SimulationTransition::Complete {
            position,
            work_used,
            ..
        } => {
            assert_eq!(work_used, 1);
            assert_eq!(
                position.engine.observe_for_simulation(PlayerId(1)).unwrap(),
                apply(&world, &action)
                    .engine
                    .observe_for_simulation(PlayerId(1))
                    .unwrap()
            );
        }
    }
    let child = apply(&world, &action);
    assert!(child.semantic_pending.is_none());
    assert!(child.fork_after(&action, 1000).is_err());
    advance(&mut live, PlayerId(1), action.kind, true);
    assert_eq!(
        live.objects_in(live.location(ZoneKind::Hand, Some(PlayerId(1))))
            .len(),
        2
    );
    advance(&mut live, PlayerId(1), SimulationActionKind::Keep, true);
    assert!(
        live.observe_for_simulation(PlayerId(1))
            .unwrap()
            .players
            .iter()
            .all(|player| player.opening_hand.status == crate::state::OpeningHandStatus::Kept)
    );
}

#[test]
fn simulation_opening_rejects_forged_counts_and_orders_bottom_choices() {
    let live = bottoming();
    for change in 0..3 {
        let mut observation = live.observe_for_simulation(PlayerId(1)).unwrap();
        match change {
            0 => observation.players[0].opening_hand.mulligans_taken += 1,
            1 => observation.opening_bottom.as_mut().unwrap().count += 1,
            _ => observation
                .opening_bottom
                .as_mut()
                .unwrap()
                .candidates
                .reverse(),
        }
        assert!(ObservedSimulationPosition::import(live.pack.clone(), observation).is_err());
    }
    let cards = [AnalysisHandle(1), AnalysisHandle(2), AnalysisHandle(3)];
    let mut selected = Vec::new();
    assert!(super::super::simulation_choice_actions::ordered(
        &cards,
        2,
        2,
        6,
        |cards| selected.push(cards)
    ));
    assert_eq!(selected.len(), 6);
    assert!(selected.contains(&vec![AnalysisHandle(1), AnalysisHandle(2)]));
    assert!(selected.contains(&vec![AnalysisHandle(2), AnalysisHandle(1)]));
}

#[test]
fn simulation_second_mulligan_preserves_only_selected_bottom_order() {
    let mut live = bottoming();
    let first = imported(&live, PlayerId(1))
        .legal_actions(32)
        .unwrap()
        .actions
        .remove(0);
    advance(&mut live, PlayerId(1), first.kind, true);
    advance(
        &mut live,
        PlayerId(1),
        SimulationActionKind::Mulligan,
        false,
    );
    let observed = live.observe_for_simulation(PlayerId(1)).unwrap();
    assert_eq!(observed.opening_bottom.as_ref().unwrap().count, 2);
    let hand = observed
        .zones
        .iter()
        .find(|zone| zone.kind == ZoneKind::Hand && zone.owner == Some(PlayerId(1)))
        .unwrap();
    let first = &hand.known[0];
    let second = hand
        .known
        .iter()
        .find(|card| card.definition != first.definition)
        .expect("fixture draws distinct cards");
    let selected = vec![first.handle, second.handle];
    let definitions = [first.definition, second.definition];
    let world = imported(&live, PlayerId(1));
    let reversed = apply(
        &world,
        &SimulationAction {
            player: PlayerId(1),
            kind: SimulationActionKind::SelectCards(vec![second.handle, first.handle]),
        },
    );
    advance(
        &mut live,
        PlayerId(1),
        SimulationActionKind::SelectCards(selected),
        true,
    );
    for (engine, expected) in [
        (&live, vec![definitions[1], definitions[0]]),
        (&*reversed.engine, vec![definitions[0], definitions[1]]),
    ] {
        let observed = engine.observe_for_simulation(PlayerId(1)).unwrap();
        let library = observed
            .zones
            .iter()
            .find(|zone| zone.kind == ZoneKind::Library && zone.owner == Some(PlayerId(1)))
            .unwrap();
        assert_eq!(library.known.len(), 2);
        assert_eq!(
            library
                .positions
                .iter()
                .map(|position| position.index)
                .collect::<Vec<_>>(),
            vec![0, 1]
        );
        assert_eq!(
            library
                .positions
                .iter()
                .map(|position| library
                    .known
                    .iter()
                    .find(|card| card.handle == position.card)
                    .unwrap()
                    .definition)
                .collect::<Vec<_>>(),
            expected
        );
        let opponent = engine.observe_for_simulation(PlayerId(2)).unwrap();
        let unknown = opponent
            .zones
            .iter()
            .find(|zone| zone.kind == ZoneKind::Library && zone.owner == Some(PlayerId(1)))
            .unwrap();
        assert_eq!(unknown.count, library.count);
        assert!(unknown.known.is_empty());
        assert!(unknown.positions.is_empty());
        assert_eq!(
            imported(engine, PlayerId(1))
                .engine
                .observe_for_simulation(PlayerId(1))
                .unwrap(),
            observed
        );
    }
    advance(&mut live, PlayerId(1), SimulationActionKind::Keep, true);
}
