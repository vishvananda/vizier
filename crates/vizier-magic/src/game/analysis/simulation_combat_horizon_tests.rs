use super::*;
use crate::bot_search::{MaterialEvaluator, SearchLimits, SearchScore, minimax};
use crate::state::GameInt;

fn board(opposing_creature: bool) -> HypotheticalPosition {
    let mut live = engine(false);
    let forest = live.pack.id_for_oracle(FOREST).unwrap();
    for player in [PlayerId(1), PlayerId(2)] {
        let hand = live
            .objects_in(live.location(ZoneKind::Hand, Some(player)))
            .to_vec();
        for card in hand {
            let zone = if live.card_definition(card) == Some(forest)
                || player == PlayerId(1)
                || opposing_creature
            {
                ZoneKind::Battlefield
            } else {
                ZoneKind::Graveyard
            };
            move_card(&mut live, card, zone);
        }
    }
    let address = live.state.active_flow_address();
    let started = live.state.next_timestamp;
    let game = live.state.instances.get_mut(address.game).unwrap();
    game.players.get_mut(&PlayerId(2)).unwrap().life = GameInt::new(2);
    let turn = &mut game.flows.get_mut(address.flow).unwrap().turn;
    turn.started_at = started;
    turn.player_turn_starts = [PlayerId(1), PlayerId(2)]
        .into_iter()
        .map(|player| (player, started))
        .collect::<std::collections::BTreeMap<_, _>>()
        .into();
    let root = at_decision(position(&live), false);
    for player in [PlayerId(1), PlayerId(2)] {
        assert_eq!(root.engine.available_mana_abilities(player).len(), 2);
    }
    root
}

fn at_decision(mut root: HypotheticalPosition, block: bool) -> HypotheticalPosition {
    for _ in 0..32 {
        let actions = root.legal_actions(64).unwrap();
        if actions.actions.iter().any(|action| {
            matches!(action.kind, SimulationActionKind::Block(_)) == block
                && matches!(
                    action.kind,
                    SimulationActionKind::Block(_) | SimulationActionKind::Attack { .. }
                )
        }) {
            return root;
        }
        let pass = actions
            .actions
            .iter()
            .find(|action| action.kind == SimulationActionKind::Pass)
            .unwrap();
        root = apply(&root, pass);
    }
    panic!("combat declaration unavailable");
}

fn attack(root: &HypotheticalPosition) -> SimulationAction {
    root.legal_actions(64).unwrap().actions.into_iter().find(|action| {
        matches!(&action.kind,SimulationActionKind::Attack{attackers,..} if attackers.len()==1)
    }).unwrap()
}

fn limits(depth: u16) -> SearchLimits {
    SearchLimits {
        max_depth: depth,
        max_nodes: 2048,
        max_rules_work: 100_000,
        ..SearchLimits::default()
    }
}

#[test]
fn simulation_combat_horizon_finds_lethal_with_untapped_mana_on_both_sides() {
    let root = board(false);
    let before = root.transposition_key();
    let report = minimax(
        &root,
        &MaterialEvaluator::new(root.engine.pack.clone()),
        PlayerId(1),
        limits(2),
    )
    .unwrap();
    assert_eq!(report.completed_depth, 2);
    assert!(!report.interrupted);
    assert!(report.score.is_some_and(SearchScore::is_win));
    assert_eq!(report.action, Some(attack(&root)));
    assert_eq!(root.transposition_key(), before);
}

#[test]
fn simulation_combat_horizon_blocks_lethal_with_untapped_mana_on_both_sides() {
    let root = board(true);
    let root = at_decision(apply(&root, &attack(&root)), true);
    let before = root.transposition_key();
    let report = minimax(
        &root,
        &MaterialEvaluator::new(root.engine.pack.clone()),
        PlayerId(2),
        limits(1),
    )
    .unwrap();
    assert_eq!(report.completed_depth, 1);
    assert!(!report.interrupted);
    assert!(report.score.unwrap() > SearchScore::LOSS);
    assert!(
        matches!(report.action.unwrap().kind,SimulationActionKind::Block(pairs) if pairs.len()==1)
    );
    assert_eq!(root.transposition_key(), before);
}

#[test]
fn simulation_combat_horizon_retains_choices_costs_and_stops_after_real_damage() {
    let root = board(false);
    assert_eq!(root.horizon_completion(), None);
    let before = root.transposition_key();
    let mut world = apply(&root, &attack(&root));
    assert_eq!(
        world.horizon_completion(),
        Some(SimulationHorizonCompletion::CombatDamage)
    );
    let actions = world.legal_actions(64).unwrap();
    assert!(actions.complete);
    assert!(
        actions
            .actions
            .iter()
            .any(|action| matches!(action.kind, SimulationActionKind::ActivateMana { .. }))
    );
    assert!(
        actions
            .actions
            .iter()
            .any(|action| action.kind == SimulationActionKind::Pass)
    );
    for _ in 0..16 {
        if world.terminal().is_some() {
            break;
        }
        assert_eq!(
            world.horizon_completion(),
            Some(SimulationHorizonCompletion::CombatDamage)
        );
        let action = world
            .legal_actions(64)
            .unwrap()
            .actions
            .into_iter()
            .find(|action| {
                action.kind == SimulationActionKind::Pass
                    || matches!(&action.kind,SimulationActionKind::Block(pairs) if pairs.is_empty())
            })
            .unwrap();
        assert!(matches!(
            world.fork_after(&action, 0).unwrap(),
            SimulationTransition::WorkLimit { work_used: 0 }
        ));
        match world.fork_after(&action, 1000).unwrap() {
            SimulationTransition::Complete {
                position,
                horizon_cost,
                work_used,
            } => {
                // Nothing in combat is reversible planning: a pass either
                // hands priority over or moves the combat on.
                assert_ne!(horizon_cost, SimulationHorizonCost::ReversiblePlanning);
                assert!(work_used > 0);
                world = position;
            }
            SimulationTransition::WorkLimit { .. } | SimulationTransition::Illegal { .. } => {
                panic!("bounded ordinary combat")
            }
        }
    }
    assert_eq!(world.terminal().unwrap().winners, vec![PlayerId(1)]);
    assert_eq!(world.horizon_completion(), None);
    assert_eq!(root.transposition_key(), before);
    let empty = root
        .legal_actions(64)
        .unwrap()
        .actions
        .into_iter()
        .find(|action| {
            matches!(&action.kind,
        SimulationActionKind::Attack{attackers,..} if attackers.is_empty())
        })
        .unwrap();
    assert_eq!(apply(&root, &empty).horizon_completion(), None);
}
