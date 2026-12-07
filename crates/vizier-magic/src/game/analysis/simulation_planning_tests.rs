use super::*;

fn ready() -> MagicEngine {
    let mut live = engine(false);
    let forest = live.pack.id_for_oracle(FOREST).unwrap();
    let lands = live
        .objects_in(live.location(ZoneKind::Hand, Some(PlayerId(1))))
        .iter()
        .copied()
        .filter(|card| live.card_definition(*card) == Some(forest))
        .collect::<Vec<_>>();
    for land in lands {
        move_card(&mut live, land, ZoneKind::Battlefield);
    }
    live
}

fn select(
    position: &HypotheticalPosition,
    predicate: impl Fn(&SimulationActionKind) -> bool,
) -> SimulationAction {
    position
        .legal_actions(64)
        .unwrap()
        .actions
        .into_iter()
        .find(|action| predicate(&action.kind))
        .unwrap()
}

fn step(
    position: &HypotheticalPosition,
    action: &SimulationAction,
    cost: SimulationHorizonCost,
) -> HypotheticalPosition {
    match position.fork_after(action, 10_000).unwrap() {
        SimulationTransition::Complete {
            position,
            work_used,
            horizon_cost,
        } => {
            assert_eq!(horizon_cost, cost);
            assert!(work_used > 0);
            position
        }
        SimulationTransition::WorkLimit { .. } | SimulationTransition::Illegal { .. } => {
            panic!("ordinary transition")
        }
    }
}

#[test]
fn simulation_planning_cast_sources_cancel_preserve_rules_state_and_transposition_key() {
    let live = ready();
    let original = position(&live);
    let original_key = original.planning_cycle_key().unwrap();
    let cast = select(&original, |kind| {
        matches!(kind, SimulationActionKind::Cast(_))
    });
    let pending = step(&original, &cast, SimulationHorizonCost::ReversiblePlanning);
    assert!(pending.requires_planning_completion());
    assert!(pending.planning_cycle_key().is_some());
    let source = select(&pending, |kind| {
        matches!(kind, SimulationActionKind::PaySource { .. })
    });
    let staged = step(&pending, &source, SimulationHorizonCost::ReversiblePlanning);
    assert!(staged.requires_planning_completion());
    let cancel = select(&staged, |kind| {
        matches!(kind, SimulationActionKind::CancelPayment)
    });
    let cancelled = step(&staged, &cancel, SimulationHorizonCost::ReversiblePlanning);
    assert!(!cancelled.requires_planning_completion());
    assert_eq!(cancelled.engine.state, original.engine.state);
    assert_eq!(cancelled.planning_cycle_key(), Some(original_key));
    // The transposition key reads the rules state alone, so cancelling back
    // returns to the same key; the planning cycle key tells the routes apart.
    assert_eq!(cancelled.transposition_key(), original.transposition_key());
    assert_eq!(
        cancelled.legal_actions(64).unwrap().actions,
        original.legal_actions(64).unwrap().actions
    );
    assert_eq!(original.planning_cycle_key(), Some(original_key));
}

fn compare_owned(position: &HypotheticalPosition) {
    let original = position.engine.serialization_record();
    for action in position.legal_actions(64).unwrap().actions {
        for budget in [0, 8, 4_096] {
            let forked = position.fork_after(&action, budget).unwrap();
            let owned = position.fork().advance_owned(&action, budget).unwrap();
            match (forked, owned) {
                (
                    SimulationTransition::WorkLimit { work_used: left },
                    SimulationTransition::WorkLimit { work_used: right },
                ) => assert_eq!(left, right),
                (
                    SimulationTransition::Complete {
                        position: left,
                        work_used: left_work,
                        horizon_cost: left_cost,
                    },
                    SimulationTransition::Complete {
                        position: right,
                        work_used: right_work,
                        horizon_cost: right_cost,
                    },
                ) => {
                    assert_eq!(left_work, right_work);
                    assert_eq!(left_cost, right_cost);
                    assert_eq!(
                        left.engine.serialization_record(),
                        right.engine.serialization_record()
                    );
                    assert_eq!(left.transposition_key(), right.transposition_key());
                    assert_eq!(left.planning_cycle_key(), right.planning_cycle_key());
                    assert_eq!(left.horizon_completion(), right.horizon_completion());
                    assert_eq!(
                        left.legal_actions(64).unwrap().actions,
                        right.legal_actions(64).unwrap().actions
                    );
                }
                _ => panic!("owned advance changed the rules-work boundary"),
            }
            assert_eq!(position.engine.serialization_record(), original);
        }
    }
}

#[test]
fn owned_simulation_matches_forks_through_planning_payment_and_stack() {
    let initial = position(&ready());
    compare_owned(&initial);
    let cast = select(&initial, |kind| {
        matches!(kind, SimulationActionKind::Cast(_))
    });
    let pending = step(&initial, &cast, SimulationHorizonCost::ReversiblePlanning);
    compare_owned(&pending);
    let source = select(&pending, |kind| {
        matches!(kind, SimulationActionKind::PaySource { .. })
    });
    let staged = step(&pending, &source, SimulationHorizonCost::ReversiblePlanning);
    compare_owned(&staged);
    let source = select(&staged, |kind| {
        matches!(kind, SimulationActionKind::PaySource { .. })
    });
    let staged = step(&staged, &source, SimulationHorizonCost::ReversiblePlanning);
    let pay = select(&staged, |kind| {
        matches!(kind, SimulationActionKind::CommitPayment)
    });
    let stacked = step(&staged, &pay, SimulationHorizonCost::Committed);
    compare_owned(&stacked);
    let pass = select(&stacked, |kind| matches!(kind, SimulationActionKind::Pass));
    // The caster's pass only gives the opponent the move over the spell.
    let response = step(&stacked, &pass, SimulationHorizonCost::PriorityHandoff);
    compare_owned(&response);
}

#[test]
fn owned_simulation_preserves_invalid_action_and_zero_budget_contracts() {
    let world = position(&ready());
    let mut invalid = select(&world, |kind| matches!(kind, SimulationActionKind::Pass));
    invalid.player = PlayerId(0);
    assert!(matches!(
        world.fork().advance_owned(&invalid, 8),
        Err(SimulationError::InvalidAction)
    ));
    assert!(matches!(
        world.fork_after(&invalid, 8),
        Err(SimulationError::InvalidAction)
    ));
    assert!(matches!(
        world.fork().advance_owned(&invalid, 0),
        Ok(SimulationTransition::WorkLimit { work_used: 0 })
    ));
}

#[test]
fn simulation_planning_fresh_pending_root_cancel_has_zero_horizon_cost() {
    let live = ready();
    let original = position(&live);
    let cast = select(&original, |kind| {
        matches!(kind, SimulationActionKind::Cast(_))
    });
    let pending = step(&original, &cast, SimulationHorizonCost::ReversiblePlanning);
    // A new independently imported payment root has no saved settled ancestor.
    let imported = position(&pending.engine);
    let cancel = select(&imported, |kind| {
        matches!(kind, SimulationActionKind::CancelPayment)
    });
    let child = step(
        &imported,
        &cancel,
        SimulationHorizonCost::ReversiblePlanning,
    );
    assert!(child.planning_cycle_key().is_some());
    assert!(!child.requires_planning_completion());
}

#[test]
fn simulation_planning_committed_mana_payment_and_stack_resolution_consume_horizon() {
    let live = ready();
    let mut world = position(&live);
    for _ in 0..2 {
        let activation = select(&world, |kind| {
            matches!(kind, SimulationActionKind::ActivateMana { .. })
        });
        world = step(&world, &activation, SimulationHorizonCost::Committed);
    }
    // The floating mana pays once chosen, one mana at a time; only the
    // commit moves the game on.
    let cast = select(&world, |kind| matches!(kind, SimulationActionKind::Cast(_)));
    world = step(&world, &cast, SimulationHorizonCost::ReversiblePlanning);
    for _ in 0..2 {
        let spend = select(&world, |kind| {
            matches!(kind, SimulationActionKind::SpendFloating(_))
        });
        world = step(&world, &spend, SimulationHorizonCost::ReversiblePlanning);
    }
    let commit = select(&world, |kind| {
        matches!(kind, SimulationActionKind::CommitPayment)
    });
    world = step(&world, &commit, SimulationHorizonCost::Committed);
    assert_eq!(world.engine.stack_objects().len(), 1);
    assert_eq!(
        world.horizon_completion(),
        Some(SimulationHorizonCompletion::StackResolution)
    );
    // The caster's pass only hands priority over; the opponent's pass in
    // succession resolves the spell, and that is the progress charged.
    for cost in [
        SimulationHorizonCost::PriorityHandoff,
        SimulationHorizonCost::Committed,
    ] {
        let pass = select(&world, |kind| matches!(kind, SimulationActionKind::Pass));
        world = step(&world, &pass, cost);
    }
    assert!(world.engine.stack_objects().is_empty());
    assert_eq!(world.horizon_completion(), None);
    let world = position(&live);
    let cast = select(&world, |kind| matches!(kind, SimulationActionKind::Cast(_)));
    let pending = step(&world, &cast, SimulationHorizonCost::ReversiblePlanning);
    let mut pending = pending;
    for _ in 0..2 {
        let pay = select(&pending, |kind| {
            matches!(kind, SimulationActionKind::PaySource { .. })
        });
        pending = step(&pending, &pay, SimulationHorizonCost::ReversiblePlanning);
    }
    let pay = select(&pending, |kind| {
        matches!(kind, SimulationActionKind::CommitPayment)
    });
    let committed = step(&pending, &pay, SimulationHorizonCost::Committed);
    assert_eq!(committed.engine.stack_objects().len(), 1);
}

#[test]
fn simulation_planning_zero_cost_spell_is_committed_progress() {
    let pack = crate::game::test_support::oracle_fixture_pack(&CARDS.replace("{1}{G}", "{0}"));
    let bears = pack.id_for_oracle(BEARS).unwrap();
    let live = MagicEngine::new_with_opening_hands(
        MatchId([90; 16]),
        [91; 32],
        pack,
        [(PlayerId(1), vec![bears; 4]), (PlayerId(2), vec![bears; 4])],
        1,
    )
    .unwrap();
    let world = position(&live);
    let cast = select(&world, |kind| matches!(kind, SimulationActionKind::Cast(_)));
    let child = step(&world, &cast, SimulationHorizonCost::Committed);
    assert_eq!(child.engine.stack_objects().len(), 1);
}

#[test]
fn simulation_planning_keys_do_not_equate_public_twins_or_pending_capabilities() {
    let live = engine(false);
    let observation = live.observe_for_simulation(PlayerId(1)).unwrap();
    let root = ObservedSimulationPosition::import(live.pack.clone(), observation).unwrap();
    let first = true_hypothesis(&live, PlayerId(1), 17);
    let a = root.materialize(&first).unwrap();
    for change in 0..3 {
        let mut twin = first.clone();
        match change {
            0 => twin.independent_seed[0] ^= 1,
            1 => twin
                .zones
                .iter_mut()
                .find(|zone| zone.kind == ZoneKind::Library && zone.owner == Some(PlayerId(2)))
                .unwrap()
                .cards
                .reverse(),
            _ => twin.id += 1,
        }
        let b = root.materialize(&twin).unwrap();
        assert_eq!(
            a.information_key(PlayerId(1)),
            b.information_key(PlayerId(1))
        );
        assert_ne!(a.planning_cycle_key(), b.planning_cycle_key());
    }
    let mut sibling = a.fork();
    assert_eq!(sibling.planning_cycle_key(), a.planning_cycle_key());
    sibling.semantic_pending = Some(vizier_core::Hash256([1; 32]));
    assert_eq!(sibling.planning_cycle_key(), None);
    sibling.semantic_pending = None;
    sibling.planning_certified = false;
    assert_eq!(sibling.planning_cycle_key(), None);
}

#[test]
fn simulation_planning_pending_keys_ignore_only_protocol_reentry() {
    let initial = position(&ready());
    let cast = select(&initial, |kind| {
        matches!(kind, SimulationActionKind::Cast(_))
    });
    let pending = step(&initial, &cast, SimulationHorizonCost::ReversiblePlanning);
    let cancel = select(&pending, |kind| {
        matches!(kind, SimulationActionKind::CancelPayment)
    });
    let settled = step(&pending, &cancel, SimulationHorizonCost::ReversiblePlanning);
    let again = step(&settled, &cast, SimulationHorizonCost::ReversiblePlanning);
    assert_eq!(pending.engine.state, again.engine.state);
    assert_eq!(pending.planning_cycle_key(), again.planning_cycle_key());
    assert_ne!(pending.transposition_key(), again.transposition_key());
    assert_ne!(pending.planning_cycle_key(), settled.planning_cycle_key());
    let mut renumbered = pending.fork();
    let cursor = renumbered.engine.in_flight.as_mut().unwrap();
    cursor.meta.command_id.0 += 100;
    cursor.decision_revision.0 += 1;
    cursor.refresh_hash();
    assert_eq!(
        pending.planning_cycle_key(),
        renumbered.planning_cycle_key()
    );
    assert_ne!(pending.transposition_key(), renumbered.transposition_key());
    cursor_subject_guard(&pending);
}
fn cursor_subject_guard(pending: &HypotheticalPosition) {
    let mut unsupported = pending.fork();
    unsupported.engine.in_flight.as_mut().unwrap().subject =
        crate::game::in_flight::InFlightSubject::TurnBoundary;
    assert_eq!(unsupported.planning_cycle_key(), None);
}

#[test]
fn simulation_planning_pending_keys_keep_ordered_sources_and_allow_different_plans() {
    let initial = position(&ready());
    let cast = select(&initial, |kind| {
        matches!(kind, SimulationActionKind::Cast(_))
    });
    let pending = step(&initial, &cast, SimulationHorizonCost::ReversiblePlanning);
    let sources = pending
        .legal_actions(64)
        .unwrap()
        .actions
        .into_iter()
        .filter(|action| matches!(action.kind, SimulationActionKind::PaySource { .. }))
        .collect::<Vec<_>>();
    assert_eq!(sources.len(), 2);
    let first = step(
        &pending,
        &sources[0],
        SimulationHorizonCost::ReversiblePlanning,
    );
    let second = step(
        &pending,
        &sources[1],
        SimulationHorizonCost::ReversiblePlanning,
    );
    assert_ne!(first.planning_cycle_key(), second.planning_cycle_key());
    let forward = step(
        &first,
        &sources[1],
        SimulationHorizonCost::ReversiblePlanning,
    );
    let reverse = step(
        &second,
        &sources[0],
        SimulationHorizonCost::ReversiblePlanning,
    );
    assert_eq!(forward.engine.state, reverse.engine.state);
    assert_ne!(forward.planning_cycle_key(), reverse.planning_cycle_key());
    let cancel = select(&first, |kind| {
        matches!(kind, SimulationActionKind::CancelPayment)
    });
    let cancelled = step(&first, &cancel, SimulationHorizonCost::ReversiblePlanning);
    let replanned = step(&cancelled, &cast, SimulationHorizonCost::ReversiblePlanning);
    let different = step(
        &replanned,
        &sources[1],
        SimulationHorizonCost::ReversiblePlanning,
    );
    assert_eq!(different.planning_cycle_key(), second.planning_cycle_key());
    assert_ne!(different.planning_cycle_key(), first.planning_cycle_key());
}
