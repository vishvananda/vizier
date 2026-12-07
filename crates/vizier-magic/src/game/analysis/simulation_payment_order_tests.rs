use super::*;
use crate::ManaAbilityActivation;

const BASICS: &str = r#"{"oracle_id":"00000000-0000-0000-0000-000000000201","name":"Plains","layout":"normal","mana_cost":"","type_line":"Basic Land — Plains","oracle_text":"({T}: Add {W}.)","keywords":[],"produced_mana":["W"]}
{"oracle_id":"00000000-0000-0000-0000-000000000202","name":"Island","layout":"normal","mana_cost":"","type_line":"Basic Land — Island","oracle_text":"({T}: Add {U}.)","keywords":[],"produced_mana":["U"]}"#;

fn ready() -> MagicEngine {
    let pack = crate::game::test_support::oracle_fixture_pack(&format!("{CARDS}\n{BASICS}"));
    let forest = pack.id_for_oracle(FOREST).unwrap();
    let bears = pack.id_for_oracle(BEARS).unwrap();
    let plains = pack
        .id_for_oracle("00000000-0000-0000-0000-000000000201")
        .unwrap();
    let island = pack
        .id_for_oracle("00000000-0000-0000-0000-000000000202")
        .unwrap();
    let mut deck = vec![forest; 6];
    deck.extend([forest, plains, island, bears]);
    let mut live = MagicEngine::new_with_opening_hands(
        MatchId([81; 16]),
        [82; 32],
        pack,
        [(PlayerId(1), deck), (PlayerId(2), vec![forest; 10])],
        4,
    )
    .unwrap();
    let lands = live
        .objects_in(live.location(ZoneKind::Hand, Some(PlayerId(1))))
        .iter()
        .copied()
        .filter(|card| live.card_definition(*card) != Some(bears))
        .collect::<Vec<_>>();
    for land in lands {
        move_card(&mut live, land, ZoneKind::Battlefield);
    }
    live
}

fn ordered_sources(live: &MagicEngine, reverse: bool) -> Vec<ManaAbilityActivation> {
    let mut sources = live.available_mana_abilities(PlayerId(1));
    let bindings = live.simulation_export(PlayerId(1)).unwrap().bindings;
    sources.sort_by_key(|source| {
        bindings
            .iter()
            .find(|(_, object)| **object == source.source)
            .unwrap()
            .0
    });
    if reverse {
        sources.reverse();
    }
    sources
}

fn stage(live: &mut MagicEngine, sources: &[ManaAbilityActivation]) {
    let object = live.objects_in(live.location(ZoneKind::Hand, Some(PlayerId(1))))[0];
    assert!(matches!(
        super::super::simulation_stack_root::submit(
            live,
            PlayerId(1),
            MagicCommand::CastSpell { object }
        )
        .unwrap(),
        MagicOutcome::SuspendedPayment(_)
    ));
    // Staged as a payment stages its sources before it commits.
    for source in sources {
        assert!(
            live.stage_payment(crate::game::PaymentPart::Source(*source))
                .is_ok()
        );
    }
}

/// Takes one step of a payment on the live engine and in a world imported
/// from it, and requires the two to observe the same.
fn advance(live: &mut MagicEngine, kind: SimulationActionKind) {
    let world = position(live);
    let action = SimulationAction {
        player: PlayerId(1),
        kind,
    };
    let dispatched = crate::game::test_support::dispatch(
        &live.simulation_root(PlayerId(1)).unwrap(),
        live,
        &action,
        (ActorId(1), ClientCommandId(90001)),
    );
    assert!(matches!(
        live.submit_dispatch(dispatched),
        MagicOutcome::SuspendedPayment(_)
    ));
    let child = apply(&world, &action);
    for viewer in [PlayerId(1), PlayerId(2)] {
        assert_eq!(
            live.observe_for_simulation(viewer).unwrap(),
            child.engine.observe_for_simulation(viewer).unwrap()
        );
    }
}

fn finish(live: &mut MagicEngine, kind: SimulationActionKind) {
    let world = position(live);
    let action = SimulationAction {
        player: PlayerId(1),
        kind,
    };
    let dispatched = crate::game::test_support::dispatch(
        &live.simulation_root(PlayerId(1)).unwrap(),
        live,
        &action,
        (ActorId(1), ClientCommandId(90001)),
    );
    assert!(matches!(
        live.submit_dispatch(dispatched),
        MagicOutcome::Committed(_) | MagicOutcome::DecisionAborted
    ));
    let child = apply(&world, &action);
    for viewer in [PlayerId(1), PlayerId(2)] {
        assert_eq!(
            live.observe_for_simulation(viewer).unwrap(),
            child.engine.observe_for_simulation(viewer).unwrap()
        );
    }
}

#[test]
fn simulation_payment_order_preserves_mixed_color_residuals_after_every_choice() {
    for reverse in [false, true] {
        for finish_kind in [
            SimulationActionKind::CommitPayment,
            SimulationActionKind::CancelPayment,
        ] {
            let mut live = ready();
            let sources = ordered_sources(&live, reverse);
            stage(&mut live, &sources);
            finish(&mut live, finish_kind);
        }
    }
}

fn commit_sources(live: &mut MagicEngine, sources: &[ManaAbilityActivation]) {
    for activation in sources {
        assert!(matches!(
            super::super::simulation_stack_root::submit(
                live,
                PlayerId(1),
                MagicCommand::ActivateManaAbility {
                    activation: *activation
                }
            )
            .unwrap(),
            MagicOutcome::Committed(_)
        ));
    }
}

#[test]
fn simulation_payment_order_preserves_committed_prefix_and_immediate_cast() {
    for reverse in [false, true] {
        for all_committed in [false, true] {
            let mut live = ready();
            let mut sources = ordered_sources(&live, reverse);
            // Neither W nor U pays Bears' required G, so the final activation
            // can be staged after a mixed-color committed prefix.
            sources
                .sort_by_key(|a| live.mana_unit(*a).unwrap().kind == crate::state::ManaKind::Green);
            if all_committed {
                commit_sources(&mut live, &sources);
                let world = position(&live);
                let cast = world
                    .legal_actions(64)
                    .unwrap()
                    .actions
                    .into_iter()
                    .find(|a| matches!(a.kind, SimulationActionKind::Cast { .. }))
                    .unwrap();
                advance(&mut live, cast.kind);
            } else {
                commit_sources(&mut live, &sources[..2]);
                stage(&mut live, &sources[2..]);
            }
            // The floating mana pays once chosen, named in the payment.
            let mut staged = live.clone();
            let mut floating = Vec::new();
            while let Some(unit) = staged
                .project(PlayerId(1))
                .payment
                .filter(|payment| !payment.remaining.is_empty())
                .and_then(|_| staged.choosable_floating().first().copied())
            {
                assert!(
                    staged
                        .stage_payment(crate::game::PaymentPart::Floating(unit))
                        .is_ok()
                );
                floating.push(unit);
            }
            finish(
                &mut live,
                SimulationActionKind::Pay(crate::SimulationPaymentSelection {
                    floating,
                    ..crate::SimulationPaymentSelection::default()
                }),
            );
            // Reimport the remaining pool above the newly committed creature.
            let rebuilt = position(&live);
            for viewer in [PlayerId(1), PlayerId(2)] {
                assert_eq!(
                    live.observe_for_simulation(viewer).unwrap(),
                    rebuilt.engine.observe_for_simulation(viewer).unwrap()
                );
            }
        }
    }
}

#[test]
fn simulation_payment_order_keeps_opponent_order_unknown_and_samples_independently() {
    let mut left = ready();
    let mut right = ready();
    let forward = ordered_sources(&left, false);
    let backward = ordered_sources(&right, true);
    commit_sources(&mut left, &forward);
    commit_sources(&mut right, &backward);
    let own = left.observe_for_simulation(PlayerId(1)).unwrap();
    assert_ne!(own, right.observe_for_simulation(PlayerId(1)).unwrap());
    let a = left.observe_for_simulation(PlayerId(2)).unwrap();
    let b = right.observe_for_simulation(PlayerId(2)).unwrap();
    assert_eq!(a, b);
    assert!(a.players[0].known_mana_order.is_none());
    assert_eq!(a.players[1].known_mana_order, Some(Vec::new()));
    let decks = true_hypothesis(&left, PlayerId(2), 1).declared_decks;
    let root = ObservedSimulationPosition::import(left.pack.clone(), a.clone()).unwrap();
    let mut sampled = std::collections::BTreeSet::new();
    for seed in 0..12 {
        let world_a =
            crate::bot_search::sample_hypothesis(&left.pack, &a, &decks, [seed; 32], 99).unwrap();
        let world_b =
            crate::bot_search::sample_hypothesis(&right.pack, &b, &decks, [seed; 32], 99).unwrap();
        assert_eq!(world_a, world_b);
        assert_eq!(world_a.mana_pools[1].order, Vec::new());
        sampled.insert(world_a.mana_pools[0].order.clone());
        let imported = root.materialize(&world_a).unwrap();
        assert_eq!(
            imported.engine.observe_for_simulation(PlayerId(2)).unwrap(),
            a
        );
    }
    assert!(sampled.len() > 1);
    let a_world = root
        .materialize(&true_hypothesis(&left, PlayerId(2), 17))
        .unwrap();
    let b_world = root
        .materialize(&true_hypothesis(&right, PlayerId(2), 17))
        .unwrap();
    assert_eq!(
        a_world.information_key(PlayerId(2)),
        b_world.information_key(PlayerId(2))
    );
    assert_ne!(
        a_world.information_key(PlayerId(1)),
        b_world.information_key(PlayerId(1))
    );
    assert_ne!(a_world.planning_cycle_key(), b_world.planning_cycle_key());
}

#[test]
fn simulation_payment_order_rejects_unbounded_or_inconsistent_knowledge_and_hypotheses() {
    let mut live = ready();
    let sources = ordered_sources(&live, false);
    commit_sources(&mut live, &sources);
    let observation = live.observe_for_simulation(PlayerId(1)).unwrap();
    let hypothesis = true_hypothesis(&live, PlayerId(1), 1);
    for case in 0..6 {
        let mut bad = observation.clone();
        match case {
            0 => bad.players[0].known_mana_order = None,
            1 => bad.players[1].known_mana_order = Some(Vec::new()),
            2 => bad.players[0]
                .known_mana_order
                .as_mut()
                .unwrap()
                .pop()
                .map(|_| ())
                .unwrap(),
            3 => bad.players[0].floating_mana[0] = -1,
            4 => {
                bad.players[0].known_mana_order = Some(vec![
                    crate::state::ManaKind::White;
                    MAX_SIMULATION_MANA_UNITS + 1
                ]);
            }
            _ => {
                bad.players[1].floating_mana[0] = i64::try_from(MAX_SIMULATION_MANA_UNITS).unwrap();
            }
        }
        assert!(
            ObservedSimulationPosition::import(live.pack.clone(), bad).is_err(),
            "case {case}"
        );
    }
    let root = ObservedSimulationPosition::import(live.pack.clone(), observation).unwrap();
    for case in 0..5 {
        let mut bad = hypothesis.clone();
        match case {
            0 => {
                bad.mana_pools.pop();
            }
            1 => bad.mana_pools[1] = bad.mana_pools[0].clone(),
            2 => bad.mana_pools[0].order.reverse(),
            3 => bad.mana_pools[0].order.push(crate::state::ManaKind::Red),
            _ => {
                bad.mana_pools[1].order =
                    vec![crate::state::ManaKind::White; MAX_SIMULATION_MANA_UNITS + 1];
            }
        }
        assert_eq!(
            root.validate_hypothesis(&bad),
            Err(SimulationError::InvalidHypothesis),
            "case {case}"
        );
    }
}
