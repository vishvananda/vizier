use super::*;
use crate::bot_search::{
    MaterialEvaluator, PrototypePolicyPosition, SearchLimits, SearchScore, belief_minimax, minimax,
    sample_hypothesis,
};
use crate::state::GameInt;

#[test]
fn simulation_search_chooses_real_mana_development_and_preserves_every_root() {
    let live = engine(false);
    let observation = live.observe_for_simulation(PlayerId(1)).unwrap();
    let observed =
        ObservedSimulationPosition::import(live.pack.clone(), observation.clone()).unwrap();
    let decks = true_hypothesis(&live, PlayerId(1), 1).declared_decks;
    let worlds: Vec<_> = (1..=3)
        .map(|id| {
            let hypothesis =
                sample_hypothesis(&live.pack, &observation, &decks, [9; 32], id).unwrap();
            observed.materialize(&hypothesis).unwrap()
        })
        .collect();
    let original: Vec<_> = worlds
        .iter()
        .map(HypotheticalPosition::transposition_key)
        .collect();
    let before = live.state.canonical_hash();
    let result = belief_minimax(
        &worlds,
        &MaterialEvaluator::new(live.pack.clone()),
        PlayerId(1),
        SearchLimits {
            max_depth: 1,
            max_nodes: 128,
            ..SearchLimits::default()
        },
    )
    .unwrap();
    assert_eq!(result.completed_depth, 1);
    assert!(matches!(
        result.action.unwrap().kind,
        SimulationActionKind::PlayLand(_)
    ));
    assert_eq!(
        original,
        worlds
            .iter()
            .map(HypotheticalPosition::transposition_key)
            .collect::<Vec<_>>()
    );
    assert_eq!(live.state.canonical_hash(), before);
}

fn ready_cast_position() -> HypotheticalPosition {
    let mut live = engine(false);
    let forest = live.pack.id_for_oracle(FOREST).unwrap();
    for player in [PlayerId(1), PlayerId(2)] {
        let hand = live
            .objects_in(live.location(ZoneKind::Hand, Some(player)))
            .to_vec();
        for object in hand {
            if live.card_definition(object) == Some(forest) {
                move_card(&mut live, object, ZoneKind::Battlefield);
            }
        }
    }
    position(&live)
}

#[test]
fn simulation_search_develops_a_creature_with_opposing_mana_available() {
    let root = ready_cast_position();
    let report = belief_minimax(
        std::slice::from_ref(&root),
        &MaterialEvaluator::new(root.engine.pack.clone()),
        PlayerId(1),
        SearchLimits {
            max_depth: 2,
            max_nodes: 512,
            ..SearchLimits::default()
        },
    )
    .unwrap();
    assert_eq!(report.completed_depth, 2);
    assert!(
        matches!(
            report.action.as_ref().unwrap().kind,
            SimulationActionKind::Cast(_)
        ),
        "{:?}",
        report.candidates
    );
}

fn three_source_game() -> MagicEngine {
    let mut live = engine(false);
    let forest = live.pack.id_for_oracle(FOREST).unwrap();
    for player in [PlayerId(1), PlayerId(2)] {
        let mut sources = live
            .objects_in(live.location(ZoneKind::Hand, Some(player)))
            .iter()
            .copied()
            .filter(|object| live.card_definition(*object) == Some(forest))
            .collect::<Vec<_>>();
        sources.extend(
            live.objects_in(live.location(ZoneKind::Library, Some(player)))
                .iter()
                .copied()
                .filter(|object| live.card_definition(*object) == Some(forest))
                .take(1),
        );
        assert_eq!(sources.len(), 3);
        for source in sources {
            move_card(&mut live, source, ZoneKind::Battlefield);
        }
    }
    live
}

#[test]
fn simulation_search_finishes_a_cast_across_fresh_three_source_payment_roots() {
    let mut live = three_source_game();
    let evaluator = MaterialEvaluator::new(live.pack.clone());
    let decks = true_hypothesis(&live, PlayerId(1), 1).declared_decks;
    let mut actions = Vec::new();
    for index in 1..=6 {
        let before = live.state.canonical_hash();
        let root = live.simulation_root(PlayerId(1)).unwrap();
        let observed =
            ObservedSimulationPosition::import(live.pack.clone(), root.observation().clone())
                .unwrap();
        let worlds = (1..=2)
            .map(|id| {
                let hypothesis =
                    sample_hypothesis(&live.pack, root.observation(), &decks, [17; 32], id)
                        .unwrap();
                PrototypePolicyPosition::new(observed.materialize(&hypothesis).unwrap())
            })
            .collect::<Vec<_>>();
        let report = belief_minimax(
            &worlds,
            &evaluator,
            PlayerId(1),
            SearchLimits {
                max_depth: 3,
                max_nodes: 2_000,
                max_rules_work: 40_000,
                ..SearchLimits::default()
            },
        )
        .unwrap();
        assert!(
            report.completed_depth > 0,
            "unscored root after {actions:?}"
        );
        let action = report.action.unwrap();
        actions.push(action.kind.clone());
        assert_eq!(live.state.canonical_hash(), before);
        let dispatched = crate::game::test_support::dispatch(
            &root,
            &live,
            &action,
            (ActorId(1), ClientCommandId(600 + index)),
        );
        match live.submit_dispatch(dispatched) {
            MagicOutcome::Committed(_) if !live.stack_objects().is_empty() => {
                assert!(
                    !actions.contains(&SimulationActionKind::CancelPayment),
                    "{actions:?}"
                );
                assert_eq!(
                    actions
                        .iter()
                        .filter(|action| matches!(action, SimulationActionKind::PaySource { .. }))
                        .count(),
                    2,
                    "a two-mana spell should retain the third land: {actions:?}"
                );
                return;
            }
            MagicOutcome::Committed(_)
            | MagicOutcome::SuspendedPayment(_)
            | MagicOutcome::DecisionAborted => {}
            other => panic!("unexpected cast boundary: {other:?}"),
        }
    }
    panic!("fresh roots did not complete a real cast: {actions:?}");
}

#[test]
fn simulation_search_replans_a_wasteful_fresh_payment() {
    let mut world = position(&three_source_game());
    let cast = world
        .legal_actions(64)
        .unwrap()
        .actions
        .into_iter()
        .find(|action| matches!(action.kind, SimulationActionKind::Cast(_)))
        .unwrap();
    world = apply(&world, &cast);
    for _ in 0..3 {
        let source = world
            .legal_actions(64)
            .unwrap()
            .actions
            .into_iter()
            .find(|action| matches!(action.kind, SimulationActionKind::PaySource { .. }))
            .unwrap();
        world = apply(&world, &source);
    }
    let fresh = PrototypePolicyPosition::new(position(&world.engine));
    let report = belief_minimax(
        &[fresh],
        &MaterialEvaluator::new(world.engine.pack.clone()),
        PlayerId(1),
        SearchLimits {
            max_depth: 1,
            max_nodes: 2_000,
            max_rules_work: 40_000,
            ..SearchLimits::default()
        },
    )
    .unwrap();
    assert_eq!(report.completed_depth, 1);
    assert_eq!(
        report.action.unwrap().kind,
        SimulationActionKind::CancelPayment
    );
}

#[test]
fn simulation_search_preserves_untapped_mana_when_only_passing_is_useful() {
    let root = ready_cast_position();
    let root = apply(
        &root,
        &SimulationAction {
            player: PlayerId(1),
            kind: SimulationActionKind::Pass,
        },
    );
    assert_eq!(root.actor(), PlayerId(2));
    let report = minimax(
        &root,
        &MaterialEvaluator::new(root.engine.pack.clone()),
        PlayerId(2),
        SearchLimits {
            max_depth: 1,
            max_nodes: 128,
            ..SearchLimits::default()
        },
    )
    .unwrap();
    assert_eq!(report.action.unwrap().kind, SimulationActionKind::Pass);
}

#[test]
fn deferred_mana_policy_reports_omissions_and_keeps_manual_payment_choices() {
    use crate::bot_search::SearchPosition;
    // This policy fixture intentionally has interchangeable source facts. The
    // separate grouping regression retains sources with different readiness.
    let mut live = *ready_cast_position().engine;
    let events = live
        .objects_in(live.location(ZoneKind::Battlefield, None))
        .iter()
        .map(|object| {
            let crate::state::ObjectRole::Permanent(before) =
                &live.rules_query().object(*object).unwrap().role
            else {
                panic!("permanent")
            };
            let mut after = before.clone();
            after.controlled_since = live.active_flow().turn.started_at;
            crate::state::MagicEventKind::PermanentChanged {
                object: *object,
                before: before.clone(),
                after,
                tapped_by: None,
            }
        })
        .collect();
    super::super::materialize::setup_commit(&mut live, events).unwrap();
    let root = position(&live);
    let full = root.legal_actions(64).unwrap();
    assert!(full.complete);
    assert!(
        full.actions
            .iter()
            .any(|action| matches!(action.kind, SimulationActionKind::ActivateMana { .. }))
    );
    let filtered = PrototypePolicyPosition::new(root.clone())
        .legal_actions(64)
        .unwrap();
    assert!(!filtered.complete);
    assert!(
        filtered
            .actions
            .iter()
            .all(|action| !matches!(action.kind, SimulationActionKind::ActivateMana { .. }))
    );
    let cast = filtered
        .actions
        .iter()
        .find(|action| matches!(action.kind, SimulationActionKind::Cast(_)))
        .unwrap();
    let pending = apply(&root, cast);
    let full = pending.legal_actions(64).unwrap();
    let filtered = PrototypePolicyPosition::new(pending)
        .legal_actions(64)
        .unwrap();
    assert!(
        filtered
            .actions
            .iter()
            .all(|action| full.actions.contains(action))
    );
    assert_eq!(
        full.actions.len(),
        3,
        "two distinct forests and cancellation remain legal"
    );
    assert_eq!(
        filtered.actions.len(),
        2,
        "one forest representative and cancellation"
    );
    assert!(!filtered.complete);
    assert!(
        filtered
            .actions
            .iter()
            .any(|action| matches!(action.kind, SimulationActionKind::PaySource { .. }))
    );
    assert!(
        filtered
            .actions
            .iter()
            .any(|action| action.kind == SimulationActionKind::CancelPayment)
    );
}

#[test]
fn deferred_mana_policy_keeps_a_legal_fallback_for_a_mana_only_prefix() {
    use crate::bot_search::SearchPosition;
    let root = ready_cast_position();
    let root = apply(
        &root,
        &SimulationAction {
            player: PlayerId(1),
            kind: SimulationActionKind::Pass,
        },
    );
    let full = root.legal_actions(1).unwrap();
    assert!(!full.complete);
    assert!(matches!(
        full.actions[0].kind,
        SimulationActionKind::ActivateMana { .. }
    ));
    let filtered = PrototypePolicyPosition::new(root).legal_actions(1).unwrap();
    assert_eq!(full.actions, filtered.actions);
    assert!(!filtered.complete);
}

#[test]
fn simulation_search_does_not_reward_a_temporary_mulligan_redraw() {
    let pack = CardPack::from_artifact(CARDPACK).unwrap();
    let deck = [
        pack.id_for_oracle(FOREST).unwrap(),
        pack.id_for_oracle(BEARS).unwrap(),
    ]
    .repeat(10);
    let live = MagicEngine::new_complete_match(
        MatchId([66; 16]),
        [67; 32],
        pack.clone(),
        [(PlayerId(1), deck.clone()), (PlayerId(2), deck)],
        7,
    )
    .unwrap();
    let root = PrototypePolicyPosition::new(position(&live));
    let report = minimax(
        &root,
        &MaterialEvaluator::new(pack),
        PlayerId(1),
        SearchLimits {
            max_depth: 3,
            max_nodes: 512,
            ..SearchLimits::default()
        },
    )
    .unwrap();
    assert!(report.completed_depth > 0);
    assert_eq!(report.action.unwrap().kind, SimulationActionKind::Keep);
}

fn lethal_attack_position() -> HypotheticalPosition {
    let mut live = engine(false);
    let bears = live.pack.id_for_oracle(BEARS).unwrap();
    for player in [PlayerId(1), PlayerId(2)] {
        let hand = live
            .objects_in(live.location(ZoneKind::Hand, Some(player)))
            .to_vec();
        for object in hand {
            let zone = if player == PlayerId(1) && live.card_definition(object) == Some(bears) {
                ZoneKind::Battlefield
            } else {
                ZoneKind::Graveyard
            };
            move_card(&mut live, object, zone);
        }
    }
    // Test fixture: the creature was present at the start of this turn and the
    // opponent is at two life. The importer still rebuilds through production.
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
    let mut root = position(&live);
    for _ in 0..32 {
        let actions = root.legal_actions(64).unwrap();
        if actions
            .actions
            .iter()
            .any(|action| matches!(action.kind, SimulationActionKind::Attack { .. }))
        {
            return root;
        }
        let pass = actions
            .actions
            .into_iter()
            .find(|action| action.kind == SimulationActionKind::Pass)
            .unwrap();
        root = apply(&root, &pass);
    }
    panic!("did not reach attack decision");
}

#[test]
fn simulation_search_follows_forced_priority_to_a_real_lethal_attack() {
    let root = lethal_attack_position();
    let before = root.transposition_key();
    let report = minimax(
        &root,
        &MaterialEvaluator::new(root.engine.pack.clone()),
        PlayerId(1),
        SearchLimits {
            max_depth: 1,
            max_nodes: 64,
            work_per_transition: 1_000,
            ..SearchLimits::default()
        },
    )
    .unwrap();
    assert_eq!(report.completed_depth, 1);
    assert!(report.score.is_some_and(SearchScore::is_win));
    assert!(
        matches!(report.action.unwrap().kind, SimulationActionKind::Attack { attackers, .. } if attackers.len() == 1)
    );
    assert_eq!(root.transposition_key(), before);
}

#[test]
fn simulation_search_never_values_temporary_damage_as_removed_material() {
    let root = lethal_attack_position();
    let evaluator = MaterialEvaluator::new(root.engine.pack.clone());
    let mut view = root.observe(PlayerId(1));
    let before = crate::bot_search::SearchEvaluator::evaluate(&evaluator, &view, PlayerId(1));
    view.battlefield[0].damage = 1;
    assert_eq!(
        crate::bot_search::SearchEvaluator::evaluate(&evaluator, &view, PlayerId(1)),
        before
    );
}

fn tactical_board(opponent: &str) -> HypotheticalPosition {
    let pack = crate::game::test_support::oracle_fixture_pack(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/analysis/combat-tactics.jsonl"
    )));
    let forest = pack.id_for_oracle(FOREST).unwrap();
    let mut own_deck = vec![forest; 8];
    own_deck.push(pack.id_for_oracle(BEARS).unwrap());
    let mut other_deck = vec![forest; 8];
    other_deck.push(pack.id_for_oracle(opponent).unwrap());
    let mut live = MagicEngine::new_with_opening_hands(
        MatchId([6; 16]),
        [7; 32],
        pack,
        [(PlayerId(1), own_deck), (PlayerId(2), other_deck)],
        1,
    )
    .unwrap();
    for player in [PlayerId(1), PlayerId(2)] {
        let creature = live.objects_in(live.location(ZoneKind::Hand, Some(player)))[0];
        move_card(&mut live, creature, ZoneKind::Battlefield);
    }
    // Fixture state: both creatures predate this turn; player two is at two life.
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
    at_action(position(&live), |kind| {
        matches!(kind, SimulationActionKind::Attack { .. })
    })
}

fn at_action(
    mut root: HypotheticalPosition,
    wanted: fn(&SimulationActionKind) -> bool,
) -> HypotheticalPosition {
    for _ in 0..32 {
        let actions = root.legal_actions(64).unwrap();
        if actions.actions.iter().any(|action| wanted(&action.kind)) {
            return root;
        }
        let pass = actions
            .actions
            .iter()
            .find(|action| action.kind == SimulationActionKind::Pass)
            .unwrap();
        root = apply(&root, pass);
    }
    panic!("fixture did not reach required combat decision");
}

#[test]
fn simulation_search_blocks_lethal_damage_with_a_real_creature_trade() {
    let attack = tactical_board(BEARS);
    let all = attack.legal_actions(64).unwrap().actions.into_iter().find(|action| {
        matches!(&action.kind, SimulationActionKind::Attack { attackers, .. } if attackers.len() == 1)
    }).unwrap();
    let root = at_action(apply(&attack, &all), |kind| {
        matches!(kind, SimulationActionKind::Block(_))
    });
    let before = root.transposition_key();
    let report = minimax(
        &root,
        &MaterialEvaluator::new(root.engine.pack.clone()),
        PlayerId(2),
        SearchLimits {
            max_depth: 1,
            max_nodes: 128,
            ..SearchLimits::default()
        },
    )
    .unwrap();
    assert_eq!(report.completed_depth, 1);
    assert!(report.score.unwrap() > SearchScore::LOSS);
    assert!(
        matches!(report.action.unwrap().kind, SimulationActionKind::Block(pairs) if pairs.len() == 1)
    );
    assert_eq!(root.transposition_key(), before);
}

#[test]
fn simulation_search_holds_a_creature_that_would_die_to_a_larger_blocker() {
    let root = tactical_board("00000000-0000-0000-0000-000000000135");
    let before = root.transposition_key();
    let report = minimax(
        &root,
        &MaterialEvaluator::new(root.engine.pack.clone()),
        PlayerId(1),
        SearchLimits {
            max_depth: 2,
            max_nodes: 512,
            ..SearchLimits::default()
        },
    )
    .unwrap();
    assert_eq!(report.completed_depth, 2);
    assert!(!report.interrupted);
    assert!(
        matches!(report.action.unwrap().kind, SimulationActionKind::Attack { attackers, .. } if attackers.is_empty())
    );
    assert_eq!(root.transposition_key(), before);
}
