use super::*;
use std::collections::BTreeSet;

#[path = "simulation_payment_groups_profile_tests.rs"]
mod profiles;

fn source_definition(
    world: &HypotheticalPosition,
    action: &SimulationAction,
) -> vizier_content_magic::CardDefId {
    let SimulationActionKind::PaySource { source, .. } = action.kind else {
        panic!("payment source")
    };
    let context =
        crate::game::analysis::simulation_actions::Context::new(world, world.actor()).unwrap();
    world
        .engine
        .card_definition(context.object(source).unwrap())
        .unwrap()
}

fn source_action(world: &HypotheticalPosition, oracle: &str) -> SimulationAction {
    let definition = world.engine.pack.id_for_oracle(oracle).unwrap();
    world
        .legal_actions(MAX_SIMULATION_ACTIONS)
        .unwrap()
        .actions
        .into_iter()
        .find(|action| {
            matches!(action.kind, SimulationActionKind::PaySource { .. })
                && source_definition(world, action) == definition
        })
        .unwrap()
}

fn pending_bears(twin: bool) -> (MagicEngine, Vec<SimulationDecklist>) {
    let (mut live, decks) = fixture(twin);
    make_sources_ready(&mut live);
    cast(&mut live, &decks, BEARS);
    (live, decks)
}

fn make_sources_ready(live: &mut MagicEngine) {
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
    crate::game::analysis::materialize::setup_commit(live, events).unwrap();
}

#[test]
fn simulation_payment_groups_are_disjoint_exact_and_leave_full_api_unchanged() {
    let (live, decks) = pending_bears(false);
    let world = imported(&live, &decks, PlayerId(1));
    let before = world.transposition_key();
    let legal = world.legal_actions(MAX_SIMULATION_ACTIONS).unwrap();
    let groups = world.basic_payment_source_groups(&legal.actions).unwrap();
    assert_eq!(groups.len(), 3);
    let mut sizes = groups.iter().map(Vec::len).collect::<Vec<_>>();
    sizes.sort_unstable();
    assert_eq!(sizes, [2, 2, 4]);
    let root = live
        .simulation_root_with_profile(PlayerId(1), &decks, PROFILE)
        .unwrap();
    let mut seen = BTreeSet::new();
    for group in &groups {
        assert!(group.windows(2).all(|pair| pair[0] < pair[1]));
        let definition = source_definition(&world, &group[0]);
        for action in group {
            assert!(seen.insert(action));
            assert!(legal.actions.contains(action));
            assert_eq!(source_definition(&world, action), definition);
            crate::game::test_support::dispatch(
                &root,
                &live,
                action,
                (ActorId(1), ClientCommandId(188_000)),
            );
        }
    }
    assert_eq!(world.transposition_key(), before);
    let after = world.legal_actions(MAX_SIMULATION_ACTIONS).unwrap();
    assert_eq!(after.actions, legal.actions);
    assert_eq!(after.complete, legal.complete);
}

#[test]
fn simulation_payment_groups_preserve_color_multiplicity_and_live_counter_payment() {
    let (mut live, decks) = fixture(false);
    cast(&mut live, &decks, BOLT);
    execute(
        &mut live,
        &decks,
        SimulationActionKind::ChooseTarget(SimulationTarget::Player(PlayerId(2))),
    );
    pay(&mut live, &decks, &[MOUNTAIN]);
    execute(&mut live, &decks, SimulationActionKind::Pass);
    cast(&mut live, &decks, COUNTER);
    let spell = observation(&live, &decks, PlayerId(2)).stack[0].handle;
    execute(
        &mut live,
        &decks,
        SimulationActionKind::ChooseTarget(SimulationTarget::Card(spell)),
    );
    for remaining in [4, 3] {
        let world = imported(&live, &decks, PlayerId(2));
        let legal = world.legal_actions(MAX_SIMULATION_ACTIONS).unwrap();
        let options = world
            .basic_payment_options(&legal.actions)
            .unwrap()
            .unwrap();
        assert_eq!(
            options
                .remaining
                .iter()
                .map(|part| part.amount)
                .sum::<i64>(),
            i64::try_from(remaining - 2).unwrap()
        );
        assert!(
            options
                .remaining
                .iter()
                .all(|part| { part.kind == crate::VisibleManaRequirementKind::Blue })
        );
        assert!(options.groups.iter().any(|group| {
            group.output == crate::state::ManaKind::Blue && group.actions.len() == remaining
        }));
        let groups = world.basic_payment_source_groups(&legal.actions).unwrap();
        let island = live.pack.id_for_oracle(ISLAND).unwrap();
        let group = groups
            .iter()
            .find(|group| source_definition(&world, &group[0]) == island)
            .unwrap();
        assert_eq!(group.len(), remaining);
        execute(&mut live, &decks, group[0].kind.clone());
    }
    let world = imported(&live, &decks, PlayerId(2));
    let legal = world.legal_actions(MAX_SIMULATION_ACTIONS).unwrap();
    assert!(
        world
            .basic_payment_options(&legal.actions)
            .unwrap()
            .unwrap()
            .remaining
            .is_empty()
    );
    assert!(
        legal
            .actions
            .iter()
            .any(|a| a.kind == SimulationActionKind::CommitPayment)
    );
    assert!(
        legal
            .actions
            .iter()
            .any(|a| a.kind == SimulationActionKind::CancelPayment)
    );
    assert!(
        legal
            .actions
            .iter()
            .any(|a| matches!(a.kind, SimulationActionKind::PaySource { .. }))
    );
    execute(&mut live, &decks, SimulationActionKind::CommitPayment);
    assert_eq!(observation(&live, &decks, PlayerId(2)).stack.len(), 2);
}

#[test]
fn simulation_payment_groups_preserve_ordered_residuals_and_cancellation() {
    for reverse in [false, true] {
        let (mut live, decks) = pending_bears(false);
        let order = if reverse {
            [FOREST, MOUNTAIN, ISLAND]
        } else {
            [FOREST, ISLAND, MOUNTAIN]
        };
        for oracle in order {
            let world = imported(&live, &decks, PlayerId(1));
            let before = world.simulation_export(PlayerId(1)).unwrap().observation;
            let legal = world.legal_actions(MAX_SIMULATION_ACTIONS).unwrap();
            world.basic_payment_source_groups(&legal.actions).unwrap();
            assert_eq!(
                before,
                world.simulation_export(PlayerId(1)).unwrap().observation
            );
            let action = source_action(&world, oracle);
            execute(&mut live, &decks, action.kind);
        }
        let world = imported(&live, &decks, PlayerId(1));
        let current = world.simulation_export(PlayerId(1)).unwrap().observation;
        let actual = current
            .payment
            .as_ref()
            .unwrap()
            .selected
            .iter()
            .map(|a| {
                source_definition(
                    &world,
                    &SimulationAction {
                        player: PlayerId(1),
                        kind: SimulationActionKind::PaySource {
                            source: a.source,
                            ordinal: a.ordinal,
                            mana: a.mana,
                            accepted: None,
                            sacrifice: None,
                            counters_removed: None,
                        },
                    },
                )
            })
            .collect::<Vec<_>>();
        assert_eq!(
            actual,
            order.map(|oracle| live.pack.id_for_oracle(oracle).unwrap())
        );
        let cancelled = apply(
            &world,
            &SimulationAction {
                player: PlayerId(1),
                kind: SimulationActionKind::CancelPayment,
            },
        );
        assert!(cancelled.observe(PlayerId(1)).payment.is_none());
        assert!(
            cancelled
                .observe(PlayerId(1))
                .battlefield
                .iter()
                .all(|card| !card.tapped)
        );
        execute(&mut live, &decks, SimulationActionKind::CommitPayment);
        let current = observation(&live, &decks, PlayerId(1));
        assert_eq!(
            current.players[0].known_mana_order,
            Some(vec![if reverse {
                crate::state::ManaKind::Blue
            } else {
                crate::state::ManaKind::Red
            }])
        );
    }
}

#[test]
fn simulation_payment_groups_are_prefix_bounded_and_hidden_twin_invariant() {
    let (left, decks) = pending_bears(false);
    let (right, other_decks) = pending_bears(true);
    let a = imported(&left, &decks, PlayerId(1));
    let b = imported(&right, &other_decks, PlayerId(1));
    assert_eq!(
        observation(&left, &decks, PlayerId(1)),
        observation(&right, &other_decks, PlayerId(1))
    );
    assert_ne!(left.state.canonical_hash(), right.state.canonical_hash());
    let actions = a.legal_actions(MAX_SIMULATION_ACTIONS).unwrap().actions;
    let other = b.legal_actions(MAX_SIMULATION_ACTIONS).unwrap().actions;
    assert_eq!(actions, other);
    for length in 0..=actions.len() {
        let prefix = &actions[..length];
        let groups = a.basic_payment_source_groups(prefix).unwrap();
        assert_eq!(
            groups,
            b.basic_payment_source_groups(&other[..length]).unwrap()
        );
        assert!(
            groups
                .iter()
                .flatten()
                .all(|action| prefix.contains(action))
        );
        let mut reversed = prefix.to_vec();
        reversed.reverse();
        assert_eq!(groups, a.basic_payment_source_groups(&reversed).unwrap());
    }
}

#[test]
fn simulation_payment_groups_reject_stale_foreign_duplicate_or_unbounded_candidates() {
    let (live, decks) = pending_bears(false);
    let world = imported(&live, &decks, PlayerId(1));
    let valid = source_action(&world, ISLAND);
    let SimulationActionKind::PaySource {
        source,
        ordinal,
        mana,
        ..
    } = valid.kind
    else {
        panic!("source")
    };
    let invalid = [
        SimulationAction {
            player: PlayerId(2),
            kind: valid.kind.clone(),
        },
        SimulationAction {
            player: PlayerId(1),
            kind: SimulationActionKind::PaySource {
                source: crate::AnalysisHandle(u64::MAX),
                ordinal,
                mana,
                accepted: None,
                sacrifice: None,
                counters_removed: None,
            },
        },
        SimulationAction {
            player: PlayerId(1),
            kind: SimulationActionKind::PaySource {
                source,
                ordinal: u32::MAX,
                mana,
                accepted: None,
                sacrifice: None,
                counters_removed: None,
            },
        },
        SimulationAction {
            player: PlayerId(1),
            kind: SimulationActionKind::PaySource {
                source,
                ordinal,
                mana: Some(crate::state::ManaKind::Red.into()),
                accepted: None,
                sacrifice: None,
                counters_removed: None,
            },
        },
    ];
    for action in invalid {
        assert_eq!(
            world.basic_payment_source_groups(&[action]),
            Err(SimulationError::InvalidAction)
        );
    }
    assert_eq!(
        world.basic_payment_source_groups(&[valid.clone(), valid.clone()]),
        Err(SimulationError::InvalidAction)
    );
    assert_eq!(
        world.basic_payment_source_groups(&vec![valid.clone(); MAX_SIMULATION_ACTIONS + 1]),
        Err(SimulationError::InvalidAction)
    );
    let after = apply(&world, &valid);
    assert_eq!(
        after.basic_payment_source_groups(&[valid]),
        Err(SimulationError::InvalidAction)
    );
}

#[test]
fn simulation_context_cache_is_actor_scoped_and_cleared_before_advancing() {
    use crate::game::analysis::simulation_actions::Context;
    use std::sync::Arc;

    let (live, decks) = pending_bears(false);
    let world = imported(&live, &decks, PlayerId(1));
    let cached = Context::new(&world, PlayerId(1)).unwrap();
    assert!(Arc::ptr_eq(
        &cached,
        &Context::new(&world, PlayerId(1)).unwrap()
    ));
    let other = Context::new(&world, PlayerId(2)).unwrap();
    assert!(!Arc::ptr_eq(&cached, &other));
    assert!(other.view.payment.is_none());
    let sibling = world.fork();
    assert!(Arc::ptr_eq(
        &cached,
        &Context::new(&sibling, PlayerId(1)).unwrap()
    ));

    let action = source_action(&world, FOREST);
    let SimulationTransition::Complete {
        position: child, ..
    } = world.fork_after(&action, 1_000).unwrap()
    else {
        panic!("completed source selection")
    };
    assert!(child.action_context.get().is_none());
    let changed = Context::new(&child, child.actor()).unwrap();
    assert!(!Arc::ptr_eq(&cached, &changed));
    assert_ne!(cached.view.payment, changed.view.payment);
    assert_eq!(changed.view, child.engine.project_for_search(child.actor()));
    assert!(Arc::ptr_eq(
        &cached,
        &Context::new(&world, PlayerId(1)).unwrap()
    ));
    assert_eq!(cached.view, sibling.engine.project_for_search(PlayerId(1)));

    let cancel = child
        .legal_actions(MAX_SIMULATION_ACTIONS)
        .unwrap()
        .actions
        .into_iter()
        .find(|action| matches!(action.kind, SimulationActionKind::CancelPayment))
        .unwrap();
    let SimulationTransition::Complete {
        position: cancelled,
        ..
    } = child.advance_owned(&cancel, 1_000).unwrap()
    else {
        panic!("completed cancellation")
    };
    assert!(cancelled.action_context.get().is_none());
    let fresh = Context::new(&cancelled, cancelled.actor()).unwrap();
    assert!(fresh.view.payment.is_none());
    assert_eq!(
        fresh.view,
        cancelled.engine.project_for_search(cancelled.actor())
    );
    let pass = SimulationAction {
        player: cancelled.actor(),
        kind: SimulationActionKind::Pass,
    };
    let SimulationTransition::Complete {
        position: passed, ..
    } = cancelled.fork_after(&pass, 1_000).unwrap()
    else {
        panic!("passed priority")
    };
    assert_ne!(passed.actor(), cancelled.actor());
    assert!(passed.action_context.get().is_none());
    let next_actor = Context::new(&passed, passed.actor()).unwrap();
    assert!(!Arc::ptr_eq(&fresh, &next_actor));
    assert_eq!(
        next_actor.view,
        passed.engine.project_for_search(passed.actor())
    );
}
