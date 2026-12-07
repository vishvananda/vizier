use super::*;
use crate::bot_search::{PrototypePolicyPosition, SearchActions, SearchPosition};

#[test]
fn simulation_prototype_policy_targeted_payment_can_finish_despite_excluded_cycles() {
    use crate::bot_search::{MaterialEvaluator, SearchLimits, belief_minimax};
    let pack = CardPack::from_artifact(include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/analysis/targeted-spells.vzc"
    )))
    .unwrap();
    let island = pack.id_for_oracle(ISLAND).unwrap();
    let mountain = pack.id_for_oracle(MOUNTAIN).unwrap();
    let bolt = pack.id_for_oracle(BOLT).unwrap();
    let counter = pack.id_for_oracle(COUNTER).unwrap();
    let sorcery = pack.id_for_oracle(SORCERY).unwrap();
    let mut deck = vec![island; 12];
    deck.extend([mountain, bolt, counter, counter, sorcery]);
    let decks = [PlayerId(1), PlayerId(2)]
        .map(|player| SimulationDecklist {
            player,
            definitions: deck.clone(),
        })
        .to_vec();
    let mut live = MagicEngine::new_with_opening_hands(
        MatchId([166; 16]),
        [167; 32],
        pack.clone(),
        [(PlayerId(1), deck.clone()), (PlayerId(2), deck)],
        4,
    )
    .unwrap();
    for player in [PlayerId(1), PlayerId(2)] {
        for (definition, count) in [(island, 4), (mountain, 1)] {
            let cards = live
                .objects_in(live.location(ZoneKind::Library, Some(player)))
                .iter()
                .copied()
                .filter(|card| live.card_definition(*card) == Some(definition))
                .take(count)
                .collect::<Vec<_>>();
            for card in cards {
                move_card(&mut live, card, ZoneKind::Battlefield);
            }
        }
    }
    cast(&mut live, &decks, BOLT);
    execute(
        &mut live,
        &decks,
        SimulationActionKind::ChooseTarget(SimulationTarget::Player(PlayerId(2))),
    );
    let world = imported(&live, &decks, PlayerId(1));
    let full = world.legal_actions(MAX_SIMULATION_ACTIONS).unwrap();
    assert!(
        full.complete && full.enumeration_complete,
        "search projections plan no AutoPay, so nothing is omitted"
    );
    let policy = PrototypePolicyPosition::new(world);
    let result = belief_minimax(
        &[policy],
        &MaterialEvaluator::new(pack),
        PlayerId(1),
        SearchLimits {
            max_depth: 1,
            // The prototype policy plans each root action by evaluation; the
            // rules-backed evaluation makes it plan more before it settles,
            // and a pass that hands priority over costs it no depth.
            max_nodes: 16_384,
            max_rules_work: 655_360,
            ..SearchLimits::default()
        },
    )
    .unwrap();
    assert_eq!(result.completed_depth, 1);
    assert!(!result.interrupted);
    assert!(result.truncated_actions);
    assert!(result.action.is_some());
}

fn counter_window(twin: bool) -> (MagicEngine, Vec<SimulationDecklist>) {
    let (mut live, decks) = fixture(twin);
    extra_counters(&mut live);
    cast(&mut live, &decks, BOLT);
    target_and_pay(
        &mut live,
        &decks,
        SimulationTarget::Player(PlayerId(2)),
        &[MOUNTAIN],
    );
    execute(&mut live, &decks, SimulationActionKind::Pass);
    (live, decks)
}

fn checked_policy(
    live: &MagicEngine,
    decks: &[SimulationDecklist],
) -> (HypotheticalPosition, SearchActions<SimulationAction>) {
    let actor = super::super::hypothetical::decision_actor(live);
    let world = imported(live, decks, actor);
    let before = world.transposition_key();
    let full = world.legal_actions(MAX_SIMULATION_ACTIONS).unwrap();
    let policy = PrototypePolicyPosition::new(world.fork());
    let selected = policy.legal_actions(MAX_SIMULATION_ACTIONS).unwrap();
    assert!(
        selected
            .actions
            .iter()
            .all(|action| full.actions.contains(action))
    );
    assert_eq!(
        selected.complete,
        full.complete && selected.actions.len() == full.actions.len()
    );
    assert_eq!(selected.enumeration_complete, full.enumeration_complete);
    let root = live
        .simulation_root_with_profile(actor, decks, PROFILE)
        .unwrap();
    for action in &selected.actions {
        crate::game::test_support::dispatch(
            &root,
            live,
            action,
            (ActorId(1), ClientCommandId(188_003)),
        );
    }
    assert_eq!(world.transposition_key(), before);
    let after = world.legal_actions(MAX_SIMULATION_ACTIONS).unwrap();
    assert_eq!(after.actions, full.actions);
    assert_eq!(after.complete, full.complete);
    (world, selected)
}

#[test]
fn simulation_prototype_policy_repeats_colored_payment_and_preserves_cancel() {
    let (mut live, decks) = counter_window(false);
    cast(&mut live, &decks, COUNTER);
    let spell = observation(&live, &decks, PlayerId(2)).stack[0].handle;
    execute(
        &mut live,
        &decks,
        SimulationActionKind::ChooseTarget(SimulationTarget::Card(spell)),
    );
    for remaining in [2, 1] {
        let (world, selected) = checked_policy(&live, &decks);
        let full = world.legal_actions(MAX_SIMULATION_ACTIONS).unwrap();
        let options = world.basic_payment_options(&full.actions).unwrap().unwrap();
        assert_eq!(
            options
                .remaining
                .iter()
                .map(|part| part.amount)
                .sum::<i64>(),
            remaining
        );
        let sources = selected
            .actions
            .iter()
            .filter(|action| matches!(action.kind, SimulationActionKind::PaySource { .. }))
            .collect::<Vec<_>>();
        assert_eq!(sources.len(), 1);
        assert!(
            options
                .groups
                .iter()
                .any(|group| group.output == crate::state::ManaKind::Blue
                    && group.actions.contains(sources[0]))
        );
        assert!(
            selected
                .actions
                .iter()
                .any(|action| action.kind == SimulationActionKind::CancelPayment)
        );
        assert!(!selected.complete);
        execute(&mut live, &decks, sources[0].kind.clone());
    }
    let (world, selected) = checked_policy(&live, &decks);
    assert_eq!(
        selected
            .actions
            .iter()
            .map(|action| &action.kind)
            .collect::<Vec<_>>(),
        [
            &SimulationActionKind::CommitPayment,
            &SimulationActionKind::CancelPayment
        ]
    );
    assert!(
        world
            .legal_actions(MAX_SIMULATION_ACTIONS)
            .unwrap()
            .actions
            .iter()
            .any(|action| matches!(action.kind, SimulationActionKind::PaySource { .. }))
    );
    assert!(!selected.complete);
    execute(&mut live, &decks, SimulationActionKind::CommitPayment);
}

#[test]
fn simulation_prototype_policy_keeps_generic_colors_and_bounded_prefix_fallback() {
    let (mut live, decks) = fixture(false);
    cast(&mut live, &decks, SORCERY);
    execute(
        &mut live,
        &decks,
        SimulationActionKind::ChooseTarget(SimulationTarget::Player(PlayerId(2))),
    );
    let (world, selected) = checked_policy(&live, &decks);
    let options = world
        .basic_payment_options(&selected.actions)
        .unwrap()
        .unwrap();
    for color in [
        crate::state::ManaKind::Green,
        crate::state::ManaKind::Blue,
        crate::state::ManaKind::Red,
    ] {
        assert!(options.groups.iter().any(|group| group.output == color));
    }
    let (mut live, decks) = counter_window(false);
    cast(&mut live, &decks, COUNTER);
    let spell = observation(&live, &decks, PlayerId(2)).stack[0].handle;
    execute(
        &mut live,
        &decks,
        SimulationActionKind::ChooseTarget(SimulationTarget::Card(spell)),
    );
    let world = imported(&live, &decks, PlayerId(2));
    let policy = PrototypePolicyPosition::new(world.fork());
    let full = world.legal_actions(MAX_SIMULATION_ACTIONS).unwrap();
    for limit in 1..=full.actions.len() {
        let prefix = world.legal_actions(limit).unwrap();
        let selected = policy.legal_actions(limit).unwrap();
        assert_eq!(selected.enumeration_complete, prefix.enumeration_complete);
        assert!(!selected.actions.is_empty());
        assert!(
            selected
                .actions
                .iter()
                .all(|action| prefix.actions.contains(action))
        );
        assert!(!selected.complete);
    }
}

#[test]
fn simulation_prototype_policy_cast_copies_are_visible_and_hidden_twin_invariant() {
    let (left, decks) = counter_window(false);
    let (right, other_decks) = counter_window(true);
    let (a, selected) = checked_policy(&left, &decks);
    let (b, other) = checked_policy(&right, &other_decks);
    assert_ne!(left.state.canonical_hash(), right.state.canonical_hash());
    assert_eq!(
        a.information_key(PlayerId(2)),
        b.information_key(PlayerId(2))
    );
    assert_eq!(selected.actions, other.actions);
    assert_eq!(selected.complete, other.complete);
    let full = a.legal_actions(MAX_SIMULATION_ACTIONS).unwrap();
    let full_facts = a.cast_source_facts(&full.actions).unwrap();
    let facts = a.cast_source_facts(&selected.actions).unwrap();
    let counter = left.pack.id_for_oracle(COUNTER).unwrap();
    assert_eq!(
        full_facts
            .iter()
            .filter(|fact| fact.definition == counter)
            .count(),
        2
    );
    assert_eq!(
        facts
            .iter()
            .filter(|fact| fact.definition == counter)
            .count(),
        1
    );
    assert_eq!(
        facts
            .iter()
            .map(|fact| fact.definition)
            .collect::<std::collections::BTreeSet<_>>(),
        full_facts.iter().map(|fact| fact.definition).collect()
    );
    assert_eq!(selected.actions[0].kind, SimulationActionKind::Pass);
    assert!(!selected.complete);
}

#[test]
fn simulation_prototype_policy_prefers_opponent_targets_with_own_only_fallback() {
    let (mut live, decks) = counter_window(false);
    target_stack(&mut live, &decks, 0);
    cast(&mut live, &decks, COUNTER);
    let (world, selected) = checked_policy(&live, &decks);
    let facts = world.target_player_facts(&selected.actions).unwrap();
    assert_eq!(facts.len(), 1);
    assert_eq!(facts[0].player, PlayerId(1));
    assert!(
        selected
            .actions
            .iter()
            .any(|action| action.kind == SimulationActionKind::CancelTarget)
    );
    assert!(!selected.complete);

    // Two own spells are the only legal targets: retain both and cancellation.
    let (mut live, decks) = fixture(false);
    let bolt = live.pack.id_for_oracle(BOLT).unwrap();
    let second = live
        .objects_in(live.location(ZoneKind::Library, Some(PlayerId(1))))
        .iter()
        .copied()
        .find(|card| live.card_definition(*card) == Some(bolt))
        .unwrap();
    move_card(&mut live, second, ZoneKind::Hand);
    cast(&mut live, &decks, BOLT);
    target_and_pay(
        &mut live,
        &decks,
        SimulationTarget::Player(PlayerId(2)),
        &[MOUNTAIN],
    );
    cast(&mut live, &decks, BOLT);
    target_and_pay(
        &mut live,
        &decks,
        SimulationTarget::Player(PlayerId(2)),
        &[MOUNTAIN],
    );
    cast(&mut live, &decks, COUNTER);
    let (world, selected) = checked_policy(&live, &decks);
    let facts = world.target_player_facts(&selected.actions).unwrap();
    assert_eq!(facts.len(), 2);
    assert!(facts.iter().all(|fact| fact.player == PlayerId(1)));
    assert_eq!(selected.actions.len(), 3);
    assert!(selected.complete);
}
