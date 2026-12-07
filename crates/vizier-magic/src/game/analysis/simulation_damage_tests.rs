use super::*;
use crate::state::{CombatStage, PhaseKind, StepKind};

fn battle(twin: bool, attackers: usize, blockers: usize) -> MagicEngine {
    let pack = crate::game::test_support::oracle_fixture_pack(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/analysis/combat-tactics.jsonl"
    )));
    let forest = pack.id_for_oracle(FOREST).unwrap();
    let bears = pack.id_for_oracle(BEARS).unwrap();
    let giant = pack
        .id_for_oracle("00000000-0000-0000-0000-000000000135")
        .unwrap();
    let mut one = vec![forest; 12];
    one.extend(vec![giant; attackers]);
    let mut two = vec![forest; 12];
    two.extend(vec![bears; blockers]);
    if twin {
        one[..12].reverse();
        two[..12].reverse();
    }
    let mut live = MagicEngine::new_with_opening_hands(
        MatchId([if twin { 86 } else { 85 }; 16]),
        [if twin { 84 } else { 83 }; 32],
        pack,
        [(PlayerId(1), one), (PlayerId(2), two)],
        0,
    )
    .unwrap();
    for player in [PlayerId(1), PlayerId(2)] {
        let cards = live
            .objects_in(live.location(ZoneKind::Library, Some(player)))
            .iter()
            .copied()
            .filter(|object| live.card_definition(*object) != Some(forest))
            .collect::<Vec<_>>();
        for object in cards {
            move_card(&mut live, object, ZoneKind::Battlefield);
        }
    }
    let address = live.state.active_flow_address();
    let started = live.state.next_timestamp;
    {
        let turn = &mut live
            .state
            .instances
            .get_mut(address.game)
            .unwrap()
            .flows
            .get_mut(address.flow)
            .unwrap()
            .turn;
        turn.started_at = started;
        turn.player_turn_starts = [PlayerId(1), PlayerId(2)]
            .into_iter()
            .map(|player| (player, started))
            .collect::<std::collections::BTreeMap<_, _>>()
            .into();
    }
    timing::reach(
        &mut live,
        1,
        PhaseKind::Combat,
        Some(StepKind::DeclareAttackers),
    );
    let creatures = live.creatures();
    let attackers = creatures
        .iter()
        .copied()
        .filter(|object| live.controller(*object) == Some(PlayerId(1)))
        .collect::<Vec<_>>();
    super::super::simulation_stack_root::submit(
        &mut live,
        PlayerId(1),
        MagicCommand::DeclareAttackers {
            attacker_defenders: Vec::new(),
            attackers: attackers.clone(),
            defender: PlayerId(2),
            bands: Vec::new(),
        },
    )
    .unwrap();
    timing::reach(
        &mut live,
        1,
        PhaseKind::Combat,
        Some(StepKind::DeclareBlockers),
    );
    let blocks = creatures
        .iter()
        .copied()
        .filter(|object| live.controller(*object) == Some(PlayerId(2)))
        .enumerate()
        .map(|(index, blocker)| crate::BlockAssignment {
            blocker,
            attacker: attackers[index % attackers.len()],
        })
        .collect();
    super::super::simulation_stack_root::submit(
        &mut live,
        PlayerId(2),
        MagicCommand::DeclareBlockers { blocks },
    )
    .unwrap();
    timing::reach(
        &mut live,
        1,
        PhaseKind::Combat,
        Some(StepKind::CombatDamage),
    );
    live
}

fn imported(live: &MagicEngine, viewer: PlayerId) -> HypotheticalPosition {
    let observed = live.observe_for_simulation(viewer).unwrap();
    ObservedSimulationPosition::import(live.pack.clone(), observed)
        .unwrap()
        .materialize(&true_hypothesis(live, viewer, 91))
        .unwrap()
}

fn equal(live: &MagicEngine, world: &HypotheticalPosition) {
    for viewer in [PlayerId(1), PlayerId(2)] {
        assert_eq!(
            live.observe_for_simulation(viewer).unwrap(),
            world.engine.observe_for_simulation(viewer).unwrap()
        );
    }
}

#[test]
fn simulation_damage_completed_survivors_advance_without_dealing_damage_twice() {
    let mut live = battle(false, 1, 1);
    assert_eq!(
        live.active_flow().combat.as_ref().unwrap().stage,
        CombatStage::Damage
    );
    assert!(
        live.project(PlayerId(1))
            .battlefield
            .iter()
            .any(|card| card.damage == 2)
    );
    for _ in 0..4 {
        for viewer in [PlayerId(1), PlayerId(2)] {
            equal(&live, &imported(&live, viewer));
        }
        let world = position(&live);
        let action = SimulationAction {
            player: world.actor(),
            kind: SimulationActionKind::Pass,
        };
        super::super::simulation_stack_root::submit(
            &mut live,
            action.player,
            MagicCommand::PassPriority,
        )
        .unwrap();
        equal(&live, &apply(&world, &action));
    }
    assert_eq!(live.active_flow().turn.phase, PhaseKind::PostcombatMain);
    assert!(
        live.project(PlayerId(1))
            .battlefield
            .iter()
            .any(|card| card.damage == 2)
    );
}

#[test]
fn simulation_damage_replays_partial_choices_without_exposing_opponent_assignments() {
    let mut live = battle(false, 2, 4);
    let mut twin = battle(true, 2, 4);
    let opponent_before = live.observe_for_simulation(PlayerId(2)).unwrap();
    assert!(opponent_before.combat.as_ref().unwrap().damage_pending);
    for ordinal in 0..2 {
        let world = position(&live);
        let twin_world = position(&twin);
        assert_eq!(
            world.information_key(PlayerId(1)),
            twin_world.information_key(PlayerId(1))
        );
        let action = world
            .legal_actions(256)
            .unwrap()
            .actions
            .into_iter()
            .find(|action| matches!(action.kind, SimulationActionKind::Damage(_)))
            .unwrap();
        for engine in [&mut live, &mut twin] {
            let root = engine.simulation_root(PlayerId(1)).unwrap();
            let dispatched = crate::game::test_support::dispatch(
                &root,
                engine,
                &action,
                (ActorId(1), ClientCommandId(39_000 + ordinal)),
            );
            assert!(matches!(
                engine.submit_dispatch(dispatched),
                MagicOutcome::Committed(_)
            ));
        }
        equal(&live, &apply(&world, &action));
        if ordinal == 0 {
            assert_eq!(
                opponent_before,
                live.observe_for_simulation(PlayerId(2)).unwrap()
            );
            assert!(
                !live
                    .observe_for_simulation(PlayerId(1))
                    .unwrap()
                    .combat
                    .unwrap()
                    .assigned_damage
                    .is_empty()
            );
            equal(&live, &position(&live));
        }
    }
    assert!(
        !live
            .observe_for_simulation(PlayerId(1))
            .unwrap()
            .combat
            .unwrap()
            .damage_pending
    );
    equal(&live, &position(&live));
}

#[test]
fn simulation_combat_horizon_finishes_all_committed_damage_allocations_before_scoring() {
    use crate::bot_search::{MaterialEvaluator, SearchEvaluator, SearchLimits, minimax};
    let mut live = battle(false, 2, 4);
    // Both sides retain genuine optional mana choices after the simultaneous
    // damage batch, so the search adapter stops at the first settled priority.
    for player in [PlayerId(1), PlayerId(2)] {
        let forest = live.objects_in(live.location(ZoneKind::Library, Some(player)))[0];
        move_card(&mut live, forest, ZoneKind::Battlefield);
    }
    let root = position(&live);
    let original = root.transposition_key();
    let evaluator = MaterialEvaluator::new(live.pack.clone());
    let observe = |position: &HypotheticalPosition| {
        <HypotheticalPosition as crate::bot_search::SearchPosition>::observe(position, PlayerId(1))
    };
    let before = evaluator.evaluate(&observe(&root), PlayerId(1));
    let mut completed = root.fork();
    for index in 0..2 {
        assert_eq!(
            completed.horizon_completion(),
            Some(SimulationHorizonCompletion::CombatDamage)
        );
        let action = completed
            .legal_actions(64)
            .unwrap()
            .actions
            .into_iter()
            .find(|action| matches!(action.kind, SimulationActionKind::Damage(_)))
            .unwrap();
        match completed.fork_after(&action, 1000).unwrap() {
            SimulationTransition::Complete {
                position,
                horizon_cost,
                ..
            } => {
                assert_eq!(horizon_cost, SimulationHorizonCost::Committed);
                completed = position;
            }
            SimulationTransition::WorkLimit { .. } | SimulationTransition::Illegal { .. } => {
                panic!("bounded assignment")
            }
        }
        if index == 0 {
            assert_eq!(
                evaluator.evaluate(&observe(&completed), PlayerId(1)),
                before
            );
            assert_eq!(
                completed.horizon_completion(),
                Some(SimulationHorizonCompletion::CombatDamage)
            );
        }
    }
    assert_eq!(completed.horizon_completion(), None);
    // The search prices what it observes, so the horizon's leaf must equal the
    // completed position observed the same way.
    let expected = evaluator.evaluate(&observe(&completed), PlayerId(1));
    assert!(expected > before);
    let report = minimax(
        &root,
        &evaluator,
        PlayerId(1),
        SearchLimits {
            max_depth: 1,
            max_nodes: 512,
            ..SearchLimits::default()
        },
    )
    .unwrap();
    assert_eq!(report.completed_depth, 1);
    assert!(!report.interrupted);
    assert_eq!(report.score, Some(expected));
    assert_eq!(root.transposition_key(), original);
}

#[test]
fn simulation_damage_policy_keeps_distributions_and_reduces_source_order_work() {
    use crate::bot_search::{
        MaterialEvaluator, PrototypePolicyPosition, SearchLimits, SearchPosition, minimax,
    };
    let mut live = battle(false, 2, 4);
    for player in [PlayerId(1), PlayerId(2)] {
        let forest = live.objects_in(live.location(ZoneKind::Library, Some(player)))[0];
        move_card(&mut live, forest, ZoneKind::Battlefield);
    }
    let root = position(&live);
    let original = root.transposition_key();
    let policy = PrototypePolicyPosition::new(root.fork());
    let full = root.legal_actions(64).unwrap();
    let filtered = policy.legal_actions(64).unwrap();
    assert!(full.complete);
    assert!(!filtered.complete);
    assert_eq!(full.actions.len(), 2 * filtered.actions.len());
    let SimulationActionKind::Damage(first) = &filtered.actions[0].kind else {
        panic!("damage decision");
    };
    let source = first[0].source;
    let expected = full
        .actions
        .iter()
        .filter(|action| {
            matches!(&action.kind, SimulationActionKind::Damage(choices)
            if choices.iter().all(|choice| choice.source == source))
        })
        .cloned()
        .collect::<Vec<_>>();
    assert_eq!(filtered.actions, expected);

    // Every retained root choice still binds through the ordinary live fence.
    let fence = live.simulation_root(PlayerId(1)).unwrap();
    for action in &filtered.actions {
        fence
            .prepare_dispatch(&live, action, (ActorId(1), ClientCommandId(40_000)))
            .unwrap();
    }
    let next = match SearchPosition::fork_after(&policy, &filtered.actions[0], 1000).unwrap() {
        crate::bot_search::SearchTransition::Complete {
            position,
            horizon_cost,
            ..
        } => {
            assert_eq!(horizon_cost, 1);
            position
        }
        crate::bot_search::SearchTransition::WorkLimit { .. }
        | crate::bot_search::SearchTransition::Illegal { .. } => panic!("bounded assignment"),
    };
    assert_eq!(next.actor(), policy.actor());
    assert!(next.requires_horizon_completion());
    let remaining = next.legal_actions(64).unwrap();
    assert!(remaining.complete);
    assert!(remaining.actions.iter().all(|action| {
        matches!(&action.kind, SimulationActionKind::Damage(choices)
            if choices.iter().all(|choice| choice.source != source))
    }));

    let evaluator = MaterialEvaluator::new(live.pack.clone());
    let limits = SearchLimits {
        max_depth: 1,
        max_nodes: 4096,
        ..SearchLimits::default()
    };
    let complete = minimax(&root, &evaluator, PlayerId(1), limits).unwrap();
    let ordered = minimax(&policy, &evaluator, PlayerId(1), limits).unwrap();
    assert!(!complete.interrupted);
    assert!(!ordered.interrupted);
    assert_eq!(ordered.completed_depth, 1);
    assert_eq!(ordered.score, complete.score);
    assert_eq!(ordered.action, complete.action);
    assert!(ordered.truncated_actions);
    assert!(ordered.stats.nodes < complete.stats.nodes);
    assert!(ordered.stats.rules_work < complete.stats.rules_work);
    assert_eq!(root.transposition_key(), original);
}
