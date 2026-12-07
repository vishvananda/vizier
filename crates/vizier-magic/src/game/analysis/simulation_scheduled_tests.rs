//! Positions whose right answer depends on something scheduled for the end
//! of the turn: a creature pumped by Celestial Sword is sacrificed at the
//! next end step, and Ball Lightning cast after combat dies unused. A search
//! that scores a position before the end step sees only the bigger board.
use super::*;

const CARDS: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/cards/scheduled-effects.jsonl"
));

/// Player one at `phase` of their third turn with `battlefield` in play and
/// `hand` in hand; player two with four Forests and nothing else, at
/// `opponent_life`. Player one's library is Hill Giants.
fn board(
    battlefield: &[(&str, usize)],
    hand: &[&str],
    opponent_life: i64,
    phase: crate::state::PhaseKind,
) -> HypotheticalPosition {
    let pack = CardPack::from_json_lines(CARDS).unwrap();
    let id = |name: &str| pack.id_for_name(name).unwrap();
    // Hill Giants no three Mountains can cast, so a draw adds no choice.
    let mut first = vec![id("Hill Giant"); 16];
    first.extend(
        battlefield
            .iter()
            .flat_map(|(name, count)| vec![id(name); *count]),
    );
    first.extend(hand.iter().map(|name| id(name)));
    let second = vec![id("Forest"); 20];
    let mut live = MagicEngine::new_with_opening_hands(
        MatchId([61; 16]),
        [61; 32],
        pack,
        [(PlayerId(1), first), (PlayerId(2), second)],
        0,
    )
    .unwrap();
    let take = |live: &mut MagicEngine, player: PlayerId, name: &str, zone: ZoneKind| {
        let definition = live.pack.id_for_name(name).unwrap();
        let object = live
            .objects_in(live.location(ZoneKind::Library, Some(player)))
            .iter()
            .copied()
            .find(|object| live.card_definition(*object) == Some(definition))
            .unwrap_or_else(|| panic!("{name} for {player:?}"));
        move_card(live, object, zone);
    };
    for (name, count) in battlefield {
        for _ in 0..*count {
            take(&mut live, PlayerId(1), name, ZoneKind::Battlefield);
        }
    }
    for name in hand {
        take(&mut live, PlayerId(1), name, ZoneKind::Hand);
    }
    for _ in 0..4 {
        take(&mut live, PlayerId(2), "Forest", ZoneKind::Battlefield);
    }
    let game = live.state.active_game_id();
    live.state
        .instances
        .get_mut(game)
        .unwrap()
        .players
        .get_mut(&PlayerId(2))
        .unwrap()
        .life = opponent_life.into();
    let mut world = HypotheticalPosition::new(live, 0, BTreeMap::new());
    world.certify_planning();
    for _ in 0..300 {
        let turn = world.observe(PlayerId(1)).turn;
        if turn.ordinal == 3
            && turn.phase == phase
            && world.actor() == PlayerId(1)
            && world.stack_size() == 0
        {
            return world;
        }
        world = apply(&world, &quiet(&world));
    }
    panic!("never reached {phase:?} of the third turn");
}

/// The action that moves the game on without doing anything.
fn quiet(world: &HypotheticalPosition) -> SimulationAction {
    let actions = world.legal_actions(64).unwrap().actions;
    actions
        .iter()
        .find(|action| {
            matches!(&action.kind, SimulationActionKind::Attack { attackers, .. } if attackers.is_empty())
                || matches!(&action.kind, SimulationActionKind::Block(pairs) if pairs.is_empty())
        })
        .or_else(|| {
            actions
                .iter()
                .find(|action| action.kind == SimulationActionKind::Pass)
        })
        .unwrap_or_else(|| panic!("no quiet action among {actions:?}"))
        .clone()
}

/// What the search chooses at `depth`, as the first step of its decision.
fn choice(world: &HypotheticalPosition, depth: u16) -> Option<SimulationActionKind> {
    use crate::bot_search::{MaterialEvaluator, SearchLimits, minimax};
    let root = world
        .engine
        .omniscient_search_root()
        .with_decision_horizon()
        .with_quick_order();
    let evaluator = MaterialEvaluator::new(world.engine.pack.clone());
    let report = minimax(
        &root,
        &evaluator,
        PlayerId(1),
        SearchLimits {
            max_depth: depth,
            max_nodes: 6_000,
            max_rules_work: 8_000_000,
            work_per_transition: 100_000,
            actions_per_node: 256,
            table_entries: 1 << 14,
            deadline: None,
        },
    )
    .unwrap();
    if std::env::var_os("VIZIER_SCHEDULED_TRACE").is_some() {
        for (action, score) in &report.root_values {
            println!(
                "  depth {depth} {:?} {score:?}",
                action
                    .steps
                    .iter()
                    .map(|step| &step.kind)
                    .collect::<Vec<_>>()
            );
        }
    }
    report
        .action
        .and_then(|decision| decision.steps.first().map(|step| step.kind.clone()))
}

fn announces(choice: Option<&SimulationActionKind>) -> bool {
    matches!(
        choice,
        Some(SimulationActionKind::Cast(_) | SimulationActionKind::ActivateAbility { .. })
    )
}

/// After combat, pumping a creature with Celestial Sword only loses it at
/// the end step. Scored in the postcombat main phase, the pump was worth
/// nearly as much as passing.
#[test]
fn a_creature_sacrificed_at_the_end_step_is_not_pumped_after_combat() {
    let sword = board(
        &[
            ("Mountain", 3),
            ("Celestial Sword", 1),
            ("Grizzly Bears", 1),
        ],
        &[],
        20,
        crate::state::PhaseKind::PostcombatMain,
    );
    for depth in 1..=4 {
        assert!(!announces(choice(&sword, depth).as_ref()), "depth {depth}");
    }
}

/// Ball Lightning cast after combat is sacrificed unused. Scored before the
/// end step it was a 6/1 for three, and a one-ply search cast it.
#[test]
fn a_creature_sacrificed_at_the_end_step_is_not_cast_after_combat() {
    let lightning = board(
        &[("Mountain", 3)],
        &["Ball Lightning"],
        20,
        crate::state::PhaseKind::PostcombatMain,
    );
    for depth in 1..=4 {
        assert!(
            !announces(choice(&lightning, depth).as_ref()),
            "depth {depth}"
        );
    }
}

/// Before combat, against six life and no blockers, the same Ball
/// Lightning wins: playing the end step out must not make it worthless.
#[test]
fn a_creature_sacrificed_at_the_end_step_is_cast_when_it_wins() {
    let lightning = board(
        &[("Mountain", 3)],
        &["Ball Lightning"],
        6,
        crate::state::PhaseKind::PrecombatMain,
    );
    for depth in 2..=4 {
        assert!(
            announces(choice(&lightning, depth).as_ref()),
            "depth {depth}"
        );
    }
}

/// What MCTS over the one true world chooses, as the first step.
fn mcts_choice(world: &HypotheticalPosition, nodes: u64) -> Option<SimulationActionKind> {
    use crate::bot_search::{MaterialEvaluator, SearchLimits, belief_mcts};
    let root = world
        .engine
        .omniscient_search_root()
        .with_decision_horizon()
        .with_quick_order();
    let evaluator = MaterialEvaluator::new(world.engine.pack.clone());
    let report = belief_mcts(
        &[root],
        &evaluator,
        PlayerId(1),
        SearchLimits {
            max_depth: 6,
            max_nodes: nodes,
            max_rules_work: 8_000_000,
            work_per_transition: 100_000,
            actions_per_node: 256,
            table_entries: 1 << 14,
            deadline: None,
        },
    )
    .unwrap();
    report
        .action
        .and_then(|decision| decision.steps.first().map(|step| step.kind.clone()))
}

/// MCTS with the material evaluator finds the lethal Ball Lightning and
/// declines the one that would only be sacrificed after combat.
#[test]
fn mcts_casts_ball_lightning_only_when_it_wins() {
    use crate::state::PhaseKind;
    let lethal = board(
        &[("Mountain", 3)],
        &["Ball Lightning"],
        6,
        PhaseKind::PrecombatMain,
    );
    assert!(announces(mcts_choice(&lethal, 2_000).as_ref()));
    let wasted = board(
        &[("Mountain", 3)],
        &["Ball Lightning"],
        20,
        PhaseKind::PostcombatMain,
    );
    assert!(!announces(mcts_choice(&wasted, 2_000).as_ref()));
}
