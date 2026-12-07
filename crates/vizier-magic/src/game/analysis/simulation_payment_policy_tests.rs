//! Reduced from the permitted turn-nine duel capture, without its private state.

use super::*;
use crate::bot_search::{
    MaterialEvaluator, PrototypePolicyPosition, SearchLimits, SearchPosition, SearchTransition,
    belief_minimax,
};

const TREEFOLK: &str = "b7c0bb85-fb87-4c73-bc1b-7b4dc763c7e8";

fn expensive_payment() -> (MagicEngine, Vec<SimulationDecklist>) {
    let pack = CardPack::from_artifact(include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/analysis/targeted-spells.vzc"
    )))
    .unwrap();
    let ids =
        [TREEFOLK, MOUNTAIN, FOREST, ISLAND].map(|oracle| pack.id_for_oracle(oracle).unwrap());
    let mut deck = vec![ids[0], ids[1], ids[1], ids[2], ids[2]];
    deck.extend(std::iter::repeat_n(ids[3], 15));
    let decks = [PlayerId(1), PlayerId(2)]
        .map(|player| SimulationDecklist {
            player,
            definitions: deck.clone(),
        })
        .to_vec();
    let mut live = MagicEngine::new_with_opening_hands(
        MatchId([178; 16]),
        [179; 32],
        pack,
        [(PlayerId(1), deck.clone()), (PlayerId(2), deck)],
        7,
    )
    .unwrap();
    for player in [PlayerId(1), PlayerId(2)] {
        let hand = live
            .objects_in(live.location(ZoneKind::Hand, Some(player)))
            .to_vec();
        for card in hand {
            move_card(&mut live, card, ZoneKind::Library);
        }
    }
    for (definition, count, zone) in [
        (ids[0], 1, ZoneKind::Hand),
        (ids[1], 1, ZoneKind::Hand),
        (ids[2], 1, ZoneKind::Hand),
        (ids[1], 1, ZoneKind::Battlefield),
        (ids[2], 1, ZoneKind::Battlefield),
        (ids[3], 3, ZoneKind::Battlefield),
    ] {
        let cards = live
            .objects_in(live.location(ZoneKind::Library, Some(PlayerId(1))))
            .iter()
            .copied()
            .filter(|card| live.card_definition(*card) == Some(definition))
            .take(count)
            .collect::<Vec<_>>();
        assert_eq!(cards.len(), count);
        for card in cards {
            move_card(&mut live, card, zone);
        }
    }
    cast(&mut live, &decks, TREEFOLK);
    let current = observation(&live, &decks, PlayerId(1));
    let mountain = current
        .battlefield
        .iter()
        .find(|card| card.facts.identity == crate::AnalysisIdentity::Card(ids[1]))
        .unwrap()
        .handle;
    execute(
        &mut live,
        &decks,
        SimulationActionKind::PaySource {
            source: mountain,
            ordinal: 0,
            mana: None,
            accepted: None,
            sacrifice: None,
            counters_removed: None,
        },
    );
    (live, decks)
}

#[test]
fn simulation_payment_policy_scores_fresh_five_mana_payment_within_original_budget() {
    let (live, decks) = expensive_payment();
    let current = observation(&live, &decks, PlayerId(1));
    assert_eq!(current.payment.as_ref().unwrap().selected.len(), 1);
    let observed = ObservedSimulationPosition::import(live.pack.clone(), current).unwrap();
    let worlds = (1..=2)
        .map(|id| {
            let assumed =
                sample_hypothesis(&live.pack, observed.observation(), &decks, [17; 32], id)
                    .unwrap();
            PrototypePolicyPosition::new(observed.materialize(&assumed).unwrap())
        })
        .collect::<Vec<_>>();
    let report = belief_minimax(
        &worlds,
        &MaterialEvaluator::new(live.pack.clone()),
        PlayerId(1),
        SearchLimits {
            max_depth: 1,
            max_nodes: 1024,
            max_rules_work: 40_960,
            ..SearchLimits::default()
        },
    )
    .unwrap();
    assert!(
        report.completed_depth > 0,
        "fresh pending root remains unscored: {:?}",
        report.stats
    );
    assert!(report.action.is_some());
    assert!(report.truncated_actions);
}

#[test]
fn simulation_live_policy_offers_only_dispatchable_whole_payments() {
    let (live, decks) = expensive_payment();
    let root = live
        .simulation_root_with_profile(
            PlayerId(1),
            &decks,
            SimulationProfileId::DeclaredTargetedSpellsV1,
        )
        .unwrap();
    let observed =
        ObservedSimulationPosition::import(live.pack.clone(), root.observation().clone()).unwrap();
    let hypothesis =
        sample_hypothesis(&live.pack, observed.observation(), &decks, [17; 32], 1).unwrap();
    let policy = PrototypePolicyPosition::new(observed.materialize(&hypothesis).unwrap())
        .with_whole_payments();
    let actions = policy.legal_actions(64).unwrap().actions;
    assert!(
        actions
            .iter()
            .any(|action| matches!(action.kind, SimulationActionKind::Pay(_)))
    );
    assert!(!actions.iter().any(|action| {
        matches!(
            action.kind,
            SimulationActionKind::PaySource { .. }
                | SimulationActionKind::PaySpecial(_)
                | SimulationActionKind::SpendFloating(_)
                | SimulationActionKind::SacrificeForPayment(_)
        )
    }));
    for action in actions {
        root.prepare_dispatch(&live, &action, (ActorId(1), ClientCommandId(81)))
            .unwrap();
    }
}

fn policy_step(
    parent: &PrototypePolicyPosition,
    action: &SimulationAction,
) -> PrototypePolicyPosition {
    let native = SearchPosition::fork_after(parent.position(), action, 4096).unwrap();
    let wrapped = parent.fork_after(action, 4096).unwrap();
    match (native, wrapped) {
        (
            SearchTransition::Complete {
                position: expected,
                work_used: expected_work,
                horizon_cost: expected_horizon,
            },
            SearchTransition::Complete {
                position,
                work_used,
                horizon_cost,
            },
        ) => {
            assert_eq!(work_used, expected_work);
            assert_eq!(horizon_cost, expected_horizon);
            assert_eq!(
                position.position().engine.serialization_record(),
                expected.engine.serialization_record()
            );
            position
        }
        _ => panic!("ordinary bounded payment continuation"),
    }
}

fn cancellation_offered(position: &PrototypePolicyPosition) -> bool {
    position
        .legal_actions(64)
        .unwrap()
        .actions
        .iter()
        .any(|action| action.kind == SimulationActionKind::CancelPayment)
}

fn first_source(position: &PrototypePolicyPosition) -> SimulationAction {
    position
        .legal_actions(64)
        .unwrap()
        .actions
        .into_iter()
        .find(|action| matches!(action.kind, SimulationActionKind::PaySource { .. }))
        .unwrap()
}

#[test]
fn simulation_payment_policy_scopes_cancel_context_and_cache_identity_to_search_path() {
    let (live, decks) = expensive_payment();
    let root = PrototypePolicyPosition::new(imported(&live, &decks, PlayerId(1)));
    assert!(cancellation_offered(&root));
    let child = policy_step(&root, &first_source(&root));
    let fresh = PrototypePolicyPosition::new(child.position().fork());
    assert!(!cancellation_offered(&child));
    assert!(cancellation_offered(&fresh));
    assert!(cancellation_offered(&root));
    assert_eq!(
        child.position().transposition_key(),
        fresh.position().transposition_key()
    );
    assert_eq!(
        child.information_key(PlayerId(1)),
        fresh.information_key(PlayerId(1))
    );
    assert_ne!(child.transposition_key(), fresh.transposition_key());
    assert_ne!(child.planning_cycle_key(), fresh.planning_cycle_key());
    let full = child.position().legal_actions(64).unwrap();
    let selected = child.legal_actions(64).unwrap();
    assert!(!selected.complete);
    assert_eq!(selected.enumeration_complete, full.enumeration_complete);
    assert!(
        full.actions
            .iter()
            .any(|action| action.kind == SimulationActionKind::CancelPayment)
    );
    assert!(
        selected
            .actions
            .iter()
            .all(|action| full.actions.contains(action))
    );
    assert!(matches!(
        root.fork_after(&first_source(&root), 0).unwrap(),
        SearchTransition::WorkLimit { work_used: 0 }
    ));
    assert!(cancellation_offered(&root));
}

#[test]
fn simulation_payment_policy_resets_after_commit_and_new_announcement() {
    let (live, decks) = expensive_payment();
    let root = PrototypePolicyPosition::new(imported(&live, &decks, PlayerId(1)));
    let cancel = SimulationAction {
        player: PlayerId(1),
        kind: SimulationActionKind::CancelPayment,
    };
    let cancelled = policy_step(&root, &cancel);
    let cast = cancelled
        .legal_actions(64)
        .unwrap()
        .actions
        .into_iter()
        .find(|action| matches!(action.kind, SimulationActionKind::Cast(_)))
        .unwrap();
    let mut pending = policy_step(&cancelled, &cast);
    assert!(cancellation_offered(&pending));
    for _ in 0..5 {
        pending = policy_step(&pending, &first_source(&pending));
        assert!(!cancellation_offered(&pending));
    }
    let commit = SimulationAction {
        player: PlayerId(1),
        kind: SimulationActionKind::CommitPayment,
    };
    assert!(pending.legal_actions(64).unwrap().actions.contains(&commit));
    let committed = policy_step(&pending, &commit);
    let fresh = PrototypePolicyPosition::new(committed.position().fork());
    assert_eq!(committed.transposition_key(), fresh.transposition_key());
    assert_eq!(committed.planning_cycle_key(), fresh.planning_cycle_key());
    assert_eq!(
        committed.legal_actions(64).unwrap().actions,
        fresh.legal_actions(64).unwrap().actions
    );
}

#[test]
fn simulation_payment_policy_retains_a_nonempty_prefix_after_cancel_deferral() {
    let (mut live, decks) = fixture(false);
    cast(&mut live, &decks, SORCERY);
    execute(
        &mut live,
        &decks,
        SimulationActionKind::ChooseTarget(SimulationTarget::Player(PlayerId(2))),
    );
    let mut pending = PrototypePolicyPosition::new(imported(&live, &decks, PlayerId(1)));
    for _ in 0..3 {
        pending = policy_step(&pending, &first_source(&pending));
    }
    assert!(!cancellation_offered(&pending));
    let full = pending.position().legal_actions(64).unwrap();
    assert!(
        full.actions
            .iter()
            .any(|action| action.kind == SimulationActionKind::CommitPayment)
    );
    for limit in 1..=full.actions.len() {
        let original = pending.position().legal_actions(limit).unwrap();
        let selected = pending.legal_actions(limit).unwrap();
        assert!(!selected.actions.is_empty());
        assert!(
            selected
                .actions
                .iter()
                .all(|action| original.actions.contains(action))
        );
        assert_eq!(selected.enumeration_complete, original.enumeration_complete);
    }
}
