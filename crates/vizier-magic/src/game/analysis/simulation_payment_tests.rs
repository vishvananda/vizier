use super::*;
use crate::ManaAbilityActivation;

fn pending(twin: bool) -> MagicEngine {
    pending_with_equal_sources(twin, false)
}

fn pending_with_equal_sources(twin: bool, equal: bool) -> MagicEngine {
    let mut live = engine(twin);
    let forest = live.pack.id_for_oracle(FOREST).unwrap();
    let cards = live
        .objects_in(live.location(ZoneKind::Hand, Some(PlayerId(1))))
        .to_vec();
    for card in cards {
        if live.card_definition(card) == Some(forest) {
            move_card(&mut live, card, ZoneKind::Battlefield);
        }
    }
    if equal {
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
    }
    let object = live.objects_in(live.location(ZoneKind::Hand, Some(PlayerId(1))))[0];
    assert!(matches!(
        super::super::simulation_stack_root::submit(
            &mut live,
            PlayerId(1),
            MagicCommand::CastSpell { object },
        )
        .unwrap(),
        MagicOutcome::SuspendedPayment(_)
    ));
    live
}

fn equal(live: &MagicEngine, world: &HypotheticalPosition) {
    for viewer in [PlayerId(1), PlayerId(2)] {
        assert_eq!(
            live.observe_for_simulation(viewer).unwrap(),
            world.engine.observe_for_simulation(viewer).unwrap()
        );
    }
}

fn execute(live: &mut MagicEngine, world: &HypotheticalPosition, action: &SimulationAction) {
    let root = live.simulation_root(PlayerId(1)).unwrap();
    let original = live.in_flight.as_ref().unwrap().meta;
    let dispatched = crate::game::test_support::dispatch(
        &root,
        live,
        action,
        (ActorId(1), ClientCommandId(97_777)),
    );
    if let crate::game::test_support::Dispatch::Command(meta, _) = &dispatched {
        assert_eq!(meta.command_id, original.command_id);
        assert_eq!(meta.base_revision, original.base_revision);
        assert_eq!(meta.actor, ActorId(1));
    }
    assert!(matches!(
        live.submit_dispatch(dispatched),
        MagicOutcome::SuspendedPayment(_)
            | MagicOutcome::Committed(_)
            | MagicOutcome::DecisionAborted
    ));
    equal(live, &apply(world, action));
}

#[test]
fn simulation_payment_reimports_every_manual_choice_and_commits_with_original_identity() {
    let mut live = pending(false);
    for count in 0..=2 {
        let world = position(&live);
        equal(&live, &world);
        let observation = live.observe_for_simulation(PlayerId(1)).unwrap();
        assert_eq!(observation.payment.unwrap().selected.len(), count);
        let legal = world.legal_actions(64).unwrap();
        // Search projections plan no AutoPay, so no convenience is omitted.
        assert!(legal.complete);
        let action = legal
            .actions
            .iter()
            .find(|action| {
                if count < 2 {
                    matches!(action.kind, SimulationActionKind::PaySource { .. })
                } else {
                    matches!(action.kind, SimulationActionKind::CommitPayment)
                }
            })
            .unwrap();
        execute(&mut live, &world, action);
    }
    assert!(live.pending_payment().is_none());
    assert_eq!(live.stack_objects().len(), 1);
    equal(&live, &position(&live));
}

#[test]
fn simulation_payment_reimports_then_cancels_or_commits_without_leaking_sources() {
    for kind in [
        SimulationActionKind::CancelPayment,
        SimulationActionKind::CommitPayment,
    ] {
        let mut live = pending(false);
        let world = position(&live);
        let source = world
            .legal_actions(64)
            .unwrap()
            .actions
            .into_iter()
            .find(|action| matches!(action.kind, SimulationActionKind::PaySource { .. }))
            .unwrap();
        execute(&mut live, &world, &source);
        let world = position(&live);
        let opponent = live.observe_for_simulation(PlayerId(2)).unwrap();
        assert!(opponent.payment.is_none());
        let world = if kind == SimulationActionKind::CommitPayment {
            let source = world
                .legal_actions(64)
                .unwrap()
                .actions
                .into_iter()
                .find(|action| matches!(action.kind, SimulationActionKind::PaySource { .. }))
                .unwrap();
            execute(&mut live, &world, &source);
            position(&live)
        } else {
            world
        };
        let action = SimulationAction {
            player: PlayerId(1),
            kind,
        };
        execute(&mut live, &world, &action);
        assert!(live.pending_payment().is_none());
        equal(&live, &position(&live));
    }
}

#[test]
fn simulation_payment_hidden_twins_and_identical_source_permutations_are_equal() {
    for equal_sources in [false, true] {
        let mut left = pending_with_equal_sources(false, equal_sources);
        let mut right = pending_with_equal_sources(true, equal_sources);
        for live in [&mut left, &mut right] {
            let mut sources = live.pending_payment().unwrap().sources;
            let bindings = live.simulation_export(PlayerId(1)).unwrap().bindings;
            sources.sort_by_key(|a| {
                bindings
                    .iter()
                    .find(|(_, object)| **object == a.source)
                    .unwrap()
                    .0
            });
            // Swapping indistinguishable Forests is allowed. Different public
            // readiness facts make the source order a distinct recipient fact.
            if equal_sources && live.match_id() == MatchId([9; 16]) {
                sources.reverse();
            }
            for source in sources {
                assert!(
                    live.stage_payment(crate::game::PaymentPart::Source(source))
                        .is_ok()
                );
            }
        }
        for viewer in [PlayerId(1), PlayerId(2)] {
            assert_eq!(
                left.observe_for_simulation(viewer).unwrap(),
                right.observe_for_simulation(viewer).unwrap()
            );
        }
        let a = position(&left);
        let b = position(&right);
        assert_eq!(
            a.information_key(PlayerId(1)),
            b.information_key(PlayerId(1))
        );
        let a_actions = a.legal_actions(64).unwrap();
        let b_actions = b.legal_actions(64).unwrap();
        assert_eq!(a_actions.actions, b_actions.actions);
        assert_eq!(a_actions.complete, b_actions.complete);
    }
}

#[test]
fn simulation_payment_rejects_forged_source_activation_and_pool() {
    let mut live = pending(false);
    let source = live.pending_payment().unwrap().sources[0];
    assert!(
        live.stage_payment(crate::game::PaymentPart::Source(source))
            .is_ok()
    );
    let observed = live.observe_for_simulation(PlayerId(1)).unwrap();
    let hypothesis = true_hypothesis(&live, PlayerId(1), 17);
    for malformed in 0..5 {
        let mut changed = observed.clone();
        let payment = changed.payment.as_mut().unwrap();
        match malformed {
            0 => payment.player = PlayerId(2),
            1 => {
                payment.announcement = SimulationAnnouncement::Spell {
                    card: payment.selected[0].source,
                }
            }
            2 => payment.selected.push(payment.selected[0].clone()),
            3 => payment.selected[0].ordinal = u32::MAX,
            _ => changed.players[0].floating_mana[0] += 1,
        }
        let result = ObservedSimulationPosition::import(live.pack.clone(), changed)
            .and_then(|root| root.materialize(&hypothesis));
        assert!(result.is_err(), "admitted malformed case {malformed}");
    }
    let forged = ManaAbilityActivation {
        ability_ordinal: u32::MAX,
        ..source
    };
    assert!(
        live.stage_payment(crate::game::PaymentPart::Source(forged))
            .is_err()
    );
}

#[test]
fn simulation_payment_tracks_one_selected_cast_among_identical_hand_cards() {
    let mut live = engine(false);
    let forest = live.pack.id_for_oracle(FOREST).unwrap();
    let bears = live.pack.id_for_oracle(BEARS).unwrap();
    let lands = live
        .objects_in(live.location(ZoneKind::Hand, Some(PlayerId(1))))
        .iter()
        .copied()
        .filter(|object| live.card_definition(*object) == Some(forest))
        .collect::<Vec<_>>();
    for land in lands {
        move_card(&mut live, land, ZoneKind::Battlefield);
    }
    let extras = live
        .objects_in(live.location(ZoneKind::Library, Some(PlayerId(1))))
        .iter()
        .copied()
        .filter(|object| live.card_definition(*object) == Some(bears))
        .take(2)
        .collect::<Vec<_>>();
    let mut source = None;
    for extra in extras {
        source = Some(move_card(&mut live, extra, ZoneKind::Hand));
    }
    super::super::simulation_stack_root::submit(
        &mut live,
        PlayerId(1),
        MagicCommand::CastSpell {
            object: source.unwrap(),
        },
    )
    .unwrap();
    let world = position(&live);
    equal(&live, &world);
    let mut world = world;
    for _ in 0..2 {
        let source = world
            .legal_actions(64)
            .unwrap()
            .actions
            .into_iter()
            .find(|action| matches!(action.kind, SimulationActionKind::PaySource { .. }))
            .unwrap();
        execute(&mut live, &world, &source);
        world = position(&live);
    }
    execute(
        &mut live,
        &world,
        &SimulationAction {
            player: PlayerId(1),
            kind: SimulationActionKind::CommitPayment,
        },
    );
    equal(&live, &position(&live));
}
