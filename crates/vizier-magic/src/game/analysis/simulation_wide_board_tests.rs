//! A wide board: many creatures a side, most of them alike. The decision
//! enumeration declares interchangeable creatures by class and leaves a
//! declaration's position until the search takes it, so the search reads
//! the attack within a browser-sized budget instead of forking the engine
//! once per subset.
use super::*;

/// Player one at 16 life with two Craw Wurms and an Ironroot Treefolk
/// facing player two at 8 with two Savannah Lions and two Pearled
/// Unicorns, at player one's third precombat main phase so nothing is
/// summoning sick, and nothing in either hand, so combat is all there is.
fn wide_board() -> HypotheticalPosition {
    let pack = crate::game::test_support::supported_playtest_pack();
    let id = |name: &str| pack.id_for_name(name).unwrap();
    let green = [
        vec![id("Forest"); 6],
        vec![id("Craw Wurm"); 3],
        vec![id("Ironroot Treefolk"); 3],
        vec![id("Grizzly Bears"); 2],
    ]
    .concat();
    let white = [
        vec![id("Plains"); 6],
        vec![id("Savannah Lions"); 4],
        vec![id("Pearled Unicorn"); 4],
    ]
    .concat();
    let mut live = MagicEngine::new_with_opening_hands(
        MatchId([34; 16]),
        [10; 32],
        pack,
        [(PlayerId(1), green), (PlayerId(2), white)],
        0,
    )
    .unwrap();
    let place = |live: &mut MagicEngine, player: PlayerId, name: &str, count: usize| {
        let definition = live.pack.id_for_name(name).unwrap();
        for _ in 0..count {
            let object = [ZoneKind::Hand, ZoneKind::Library]
                .into_iter()
                .flat_map(|zone| live.objects_in(live.location(zone, Some(player))).to_vec())
                .find(|object| live.card_definition(*object) == Some(definition))
                .unwrap_or_else(|| panic!("{name} for {player:?}"));
            move_card(live, object, ZoneKind::Battlefield);
        }
    };
    place(&mut live, PlayerId(1), "Forest", 4);
    place(&mut live, PlayerId(1), "Craw Wurm", 2);
    place(&mut live, PlayerId(1), "Ironroot Treefolk", 1);
    place(&mut live, PlayerId(2), "Plains", 4);
    place(&mut live, PlayerId(2), "Savannah Lions", 2);
    place(&mut live, PlayerId(2), "Pearled Unicorn", 2);
    let game = live.state.active_game_id();
    let players = &mut live.state.instances.get_mut(game).unwrap().players;
    players.get_mut(&PlayerId(1)).unwrap().life = 16_i64.into();
    players.get_mut(&PlayerId(2)).unwrap().life = 8_i64.into();
    let mut world = HypotheticalPosition::new(live, 0, BTreeMap::new());
    world.certify_planning();
    for _ in 0..200 {
        let turn = world.observe(PlayerId(1)).turn;
        if turn.ordinal == 3
            && turn.phase == crate::state::PhaseKind::PrecombatMain
            && world.actor() == PlayerId(1)
            && world.stack_size() == 0
        {
            return world;
        }
        world = apply(&world, &quiet(&world));
    }
    panic!("never reached the third turn");
}

/// The action that moves the game on without doing anything: no attack,
/// no block, or a pass.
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

#[test]
fn interchangeable_creatures_declare_by_class_and_the_attack_is_read_within_budget() {
    use crate::bot_search::{DecisionPosition, MaterialEvaluator, SearchLimits, belief_minimax};
    let world = wide_board();
    // Into the declaration: two Wurms and a Treefolk attack in three by
    // two counts, not eight subsets; the declarations wait for the search
    // rather than forking the engine at enumeration.
    let mut combat = world.clone();
    for _ in 0..8 {
        if combat
            .legal_actions(64)
            .unwrap()
            .actions
            .iter()
            .any(|action| matches!(action.kind, SimulationActionKind::Attack { .. }))
        {
            break;
        }
        combat = apply(&combat, &quiet(&combat));
    }
    let declarations = combat.decisions(MAX_SIMULATION_ACTIONS, 4_096).unwrap();
    assert!(declarations.complete && declarations.exhaustive);
    assert_eq!(declarations.edges.len(), 6);
    assert!(
        declarations
            .edges
            .iter()
            .all(|edge| edge.position.is_none())
    );
    let all = declarations
        .edges
        .iter()
        .filter_map(|edge| match &edge.decision.steps[0].kind {
            SimulationActionKind::Attack { attackers, .. } => Some(attackers.len()),
            _ => None,
        })
        .max();
    assert_eq!(all, Some(3));
    // The evaluator's evasion core agrees with the engine's block oracle
    // on this board, creature by creature.
    {
        use crate::bot_search::SearchPosition;
        let oracle = combat.engine.block_oracle();
        let query = combat.engine.rules_query();
        let creatures = query
            .objects_in(query.location(ZoneKind::Battlefield, None))
            .iter()
            .copied()
            .filter(|object| {
                combat
                    .engine
                    .current_characteristics(*object)
                    .is_ok_and(|c| c.power.is_some())
            })
            .map(|object| (object, combat.engine.controller(object).unwrap()))
            .collect::<Vec<_>>();
        let mut expected = creatures
            .iter()
            .map(|(attacker, controller)| {
                creatures
                    .iter()
                    .filter(|(blocker, other)| {
                        other != controller && oracle.can_block(*blocker, *attacker)
                    })
                    .count()
            })
            .collect::<Vec<_>>();
        expected.sort_unstable();
        let mut reported = SearchPosition::observe(&combat, PlayerId(1))
            .permanents
            .iter()
            .filter_map(|permanent| match &permanent.kind {
                EvaluationPermanentKind::Creature(creature) => Some(creature.blockers as usize),
                _ => None,
            })
            .collect::<Vec<_>>();
        reported.sort_unstable();
        assert_eq!(reported, expected);
    }
    // The search at the declaration reads the attack within a budget a
    // browser decision has, and attacks with more than one creature.
    let root = DecisionPosition::new(combat.clone());
    let report = belief_minimax(
        std::slice::from_ref(&root),
        &MaterialEvaluator::new(combat.engine.pack.clone()),
        PlayerId(1),
        SearchLimits {
            max_depth: 2,
            max_nodes: 4_000,
            max_rules_work: 160_000,
            work_per_transition: 1_000,
            actions_per_node: 256,
            table_entries: 4_096,
            deadline: None,
        },
    )
    .unwrap();
    let candidates = report
        .candidates
        .iter()
        .map(|c| (format!("{:?}", c.action.steps[0].kind), c.score_sum))
        .collect::<Vec<_>>();
    assert!(
        report.completed_depth >= 1,
        "depth {} after {} nodes: {candidates:?}",
        report.completed_depth,
        report.stats.nodes,
    );
    let chosen = report.action.expect("a declaration");
    let excluded = report
        .excluded_actions
        .iter()
        .map(|d| format!("{:?}", d.steps[0].kind))
        .collect::<Vec<_>>();
    let SimulationActionKind::Attack { attackers, .. } = &chosen.steps[0].kind else {
        panic!("{chosen:?} with {candidates:?}");
    };
    assert!(
        attackers.len() >= 2,
        "{attackers:?} with {candidates:?}; interrupted={} truncated={} nodes={} excluded={excluded:?}",
        report.interrupted,
        report.truncated_actions,
        report.stats.nodes,
    );
}
