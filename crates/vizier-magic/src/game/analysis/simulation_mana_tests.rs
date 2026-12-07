use super::*;
use crate::ManaAbilityActivation;
use crate::state::{PhaseKind, StepKind};

fn lands(twin: bool, count: usize) -> MagicEngine {
    let mut live = engine(twin);
    let forest = live.pack.id_for_oracle(FOREST).unwrap();
    let objects = [ZoneKind::Hand, ZoneKind::Library]
        .into_iter()
        .flat_map(|zone| {
            live.objects_in(live.location(zone, Some(PlayerId(1))))
                .iter()
                .copied()
        })
        .filter(|object| live.card_definition(*object) == Some(forest))
        .take(count)
        .collect::<Vec<_>>();
    assert_eq!(objects.len(), count);
    for object in objects {
        move_card(&mut live, object, ZoneKind::Battlefield);
    }
    live
}

fn activate(live: &mut MagicEngine) {
    let activation = live.available_mana_abilities(PlayerId(1))[0];
    assert!(matches!(
        super::super::simulation_stack_root::submit(
            live,
            PlayerId(1),
            MagicCommand::ActivateManaAbility { activation }
        )
        .unwrap(),
        MagicOutcome::Committed(_)
    ));
}

fn cast(live: &mut MagicEngine) {
    let bears = live.pack.id_for_oracle(BEARS).unwrap();
    let object = live
        .objects_in(live.location(ZoneKind::Hand, Some(PlayerId(1))))
        .iter()
        .copied()
        .find(|object| live.card_definition(*object) == Some(bears))
        .unwrap();
    assert!(matches!(
        super::super::simulation_stack_root::submit(
            live,
            PlayerId(1),
            MagicCommand::CastSpell { object }
        )
        .unwrap(),
        MagicOutcome::SuspendedPayment(_) | MagicOutcome::Committed(_)
    ));
}

fn equal(live: &MagicEngine, world: &HypotheticalPosition) {
    for viewer in [PlayerId(1), PlayerId(2)] {
        assert_eq!(
            live.observe_for_simulation(viewer).unwrap(),
            world.engine.observe_for_simulation(viewer).unwrap()
        );
    }
}

fn choose(live: &mut MagicEngine, kind: SimulationActionKind) {
    let world = position(live);
    let action = SimulationAction {
        player: PlayerId(1),
        kind,
    };
    let root = live.simulation_root(PlayerId(1)).unwrap();
    let dispatched = crate::game::test_support::dispatch(
        &root,
        live,
        &action,
        (ActorId(1), ClientCommandId(55_888)),
    );
    assert!(matches!(
        live.submit_dispatch(dispatched),
        MagicOutcome::Committed(_)
            | MagicOutcome::SuspendedPayment(_)
            | MagicOutcome::DecisionAborted
    ));
    equal(live, &apply(&world, &action));
}

#[test]
fn simulation_mana_reimports_staged_payment_with_committed_base_and_cancel() {
    for cancel in [false, true] {
        let mut live = lands(false, 3);
        activate(&mut live);
        equal(&live, &position(&live));
        cast(&mut live);
        let world = position(&live);
        let source = world
            .legal_actions(64)
            .unwrap()
            .actions
            .into_iter()
            .find(|action| matches!(action.kind, SimulationActionKind::PaySource { .. }))
            .unwrap();
        choose(&mut live, source.kind);
        assert_eq!(
            live.observe_for_simulation(PlayerId(1)).unwrap().players[0].floating_mana[4],
            2
        );
        equal(&live, &position(&live));
        // The floating green pays only once chosen.
        if !cancel {
            let unit = live.choosable_floating()[0];
            choose(&mut live, SimulationActionKind::SpendFloating(unit));
        }
        choose(
            &mut live,
            if cancel {
                SimulationActionKind::CancelPayment
            } else {
                SimulationActionKind::CommitPayment
            },
        );
        equal(&live, &position(&live));
        assert_eq!(
            live.observe_for_simulation(PlayerId(1)).unwrap().players[0].floating_mana[4],
            i64::from(cancel)
        );
    }
}

#[test]
fn simulation_mana_preserves_residual_spell_pool_and_step_expiry() {
    let mut live = lands(false, 4);
    for _ in 0..3 {
        activate(&mut live);
    }
    cast(&mut live);
    // Two of the three floating green pay, each chosen; one floats on.
    for _ in 0..2 {
        let unit = live.choosable_floating()[0];
        choose(&mut live, SimulationActionKind::SpendFloating(unit));
    }
    choose(&mut live, SimulationActionKind::CommitPayment);
    assert_eq!(live.stack_objects().len(), 1);
    assert_eq!(
        live.observe_for_simulation(PlayerId(1)).unwrap().players[0].floating_mana[4],
        1
    );
    equal(&live, &position(&live));
    for _ in 0..2 {
        let world = position(&live);
        let action = SimulationAction {
            player: world.actor(),
            kind: SimulationActionKind::Pass,
        };
        super::super::simulation_stack_root::submit(
            &mut live,
            action.player,
            MagicCommand::PassPriority,
        )
        .unwrap();
        equal(&live, &apply(&world, &action));
    }
    equal(&live, &position(&live));
    timing::reach(&mut live, 1, PhaseKind::PostcombatMain, None);
    activate(&mut live);
    for _ in 0..2 {
        let world = position(&live);
        let action = SimulationAction {
            player: world.actor(),
            kind: SimulationActionKind::Pass,
        };
        super::super::simulation_stack_root::submit(
            &mut live,
            action.player,
            MagicCommand::PassPriority,
        )
        .unwrap();
        equal(&live, &apply(&world, &action));
    }
    assert_eq!(live.active_flow().turn.step, Some(StepKind::End));
    assert_eq!(
        live.observe_for_simulation(PlayerId(1)).unwrap().players[0].floating_mana,
        [0; 6]
    );
}

#[test]
fn simulation_mana_twins_omit_private_provenance_and_reject_impossible_pool() {
    let mut left = lands(false, 2);
    let mut right = lands(true, 2);
    for live in [&mut left, &mut right] {
        activate(live);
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
    assert_eq!(
        a.legal_actions(64).unwrap().actions,
        b.legal_actions(64).unwrap().actions
    );
    let mut bad = left.observe_for_simulation(PlayerId(1)).unwrap();
    bad.players[0].floating_mana[4] += 1;
    assert!(
        ObservedSimulationPosition::import(left.pack.clone(), bad)
            .and_then(|root| root.materialize(&true_hypothesis(&left, PlayerId(1), 17)))
            .is_err()
    );
    let forged = ManaAbilityActivation {
        ability_ordinal: 99,
        ..left.available_mana_abilities(PlayerId(1))[0]
    };
    assert!(left.mana_unit(forged).is_none());
}

#[test]
fn simulation_mana_profile_rejects_nonunit_or_invalid_resource_operands() {
    let live = engine(false);
    let forest = live.pack.id_for_oracle(FOREST).unwrap();
    let program = live.pack.abilities(forest)[0].programs.resolution.unwrap();
    for changed in [0, 1] {
        let mut catalog = live.pack.catalog().clone();
        let operation =
            &mut catalog.programs[usize::try_from(program.index()).unwrap()].operations[changed];
        let vizier_rules::Operation::ConstInt { value, .. } = operation else {
            panic!("constant");
        };
        *value = if changed == 0 { 99 } else { 2 };
        let pack = CardPack::from_compiled_catalog(
            catalog,
            live.pack.ruleset().clone(),
            vizier_core::Hash256([44; 32]),
        )
        .unwrap();
        // Query-only V2 does not execute mana. Simulation's stronger profile
        // must reject, despite the older opcode-only pool predicate accepting.
        assert!(super::super::super::pool_mechanics::basic_mana_only(
            &pack, forest
        ));
        assert!(!super::super::profile::unit_mana_only(&pack, forest));
    }
}

#[test]
fn simulation_mana_resets_priority_to_inactive_player_then_reimports() {
    let mut live = lands(false, 1);
    timing::reach(&mut live, 2, PhaseKind::Beginning, Some(StepKind::Draw));
    super::super::simulation_stack_root::submit(&mut live, PlayerId(2), MagicCommand::PassPriority)
        .unwrap();
    activate(&mut live);
    let observed = live.observe_for_simulation(PlayerId(1)).unwrap();
    assert_eq!(observed.timing.active_player, PlayerId(2));
    assert_eq!(observed.timing.priority_holder, Some(PlayerId(1)));
    assert!(observed.timing.passed.is_empty());
    let mut world = position(&live);
    equal(&live, &world);
    for _ in 0..2 {
        let action = SimulationAction {
            player: world.actor(),
            kind: SimulationActionKind::Pass,
        };
        super::super::simulation_stack_root::submit(
            &mut live,
            action.player,
            MagicCommand::PassPriority,
        )
        .unwrap();
        world = apply(&world, &action);
        equal(&live, &world);
        equal(&live, &position(&live));
    }
    assert_eq!(live.active_flow().turn.phase, PhaseKind::PrecombatMain);
    assert_eq!(
        live.observe_for_simulation(PlayerId(1)).unwrap().players[0].floating_mana,
        [0; 6]
    );
}

/// A bare mana activation taps a source for mana that empties at the step's
/// end: the search's leaf must see it as worse than passing, or the search
/// taps lands for nothing whenever the scores otherwise tie.
#[test]
fn a_bare_mana_activation_evaluates_below_passing() {
    use crate::bot_search::{MaterialEvaluator, SearchEvaluator, SearchPosition};
    let live = lands(false, 2);
    let world = HypotheticalPosition::new(live.clone(), 0, BTreeMap::new());
    let actor = world.actor();
    let actions = world.legal_actions(64).unwrap().actions;
    let mana = actions
        .iter()
        .find(|action| matches!(action.kind, SimulationActionKind::ActivateMana { .. }))
        .expect("a mana ability");
    let pass = actions
        .iter()
        .find(|action| action.kind == SimulationActionKind::Pass)
        .expect("pass");
    let evaluator = MaterialEvaluator::new(live.pack.clone());
    let score = |position: &HypotheticalPosition| {
        evaluator.evaluate(&SearchPosition::observe(position, actor), actor)
    };
    let before = score(&world);
    let SimulationTransition::Complete {
        position: tapped, ..
    } = world.fork_after(mana, 4096).unwrap()
    else {
        panic!("work limit");
    };
    let SimulationTransition::Complete {
        position: passed, ..
    } = world.fork_after(pass, 4096).unwrap()
    else {
        panic!("work limit");
    };
    let observation = SearchPosition::observe(&tapped, actor);
    assert_eq!(
        observation
            .floating_mana
            .iter()
            .find(|(id, _)| *id == actor)
            .map(|(_, mana)| *mana),
        Some(1)
    );
    assert!(
        score(&tapped) < before,
        "tapped {:?} before {before:?}",
        score(&tapped)
    );
    assert!(
        score(&tapped) < score(&passed),
        "tapped {:?} passed {:?}",
        score(&tapped),
        score(&passed)
    );
}

#[test]
fn a_pass_that_only_hands_priority_over_costs_no_horizon() {
    use crate::bot_search::{SearchPosition, SearchTransition};
    let world = HypotheticalPosition::new(lands(false, 1), 0, BTreeMap::new());
    let pass = |player| SimulationAction {
        player,
        kind: SimulationActionKind::Pass,
    };
    // Player one's pass in its own main phase gives player two the move in
    // the same step with the same stack: the game has not moved on.
    let SimulationTransition::Complete {
        position: handed,
        horizon_cost,
        ..
    } = world.fork_after(&pass(PlayerId(1)), 4096).unwrap()
    else {
        panic!("work limit");
    };
    assert_eq!(horizon_cost, SimulationHorizonCost::PriorityHandoff);
    assert_eq!(handed.actor(), PlayerId(2));
    // Player two's pass in succession ends the step.
    let SimulationTransition::Complete {
        position: ended,
        horizon_cost,
        ..
    } = handed.fork_after(&pass(PlayerId(2)), 4096).unwrap()
    else {
        panic!("work limit");
    };
    assert_eq!(horizon_cost, SimulationHorizonCost::Committed);
    assert_ne!(
        ended.observe(PlayerId(1)).turn.step_ordinal,
        handed.observe(PlayerId(1)).turn.step_ordinal
    );
    // The search follows a forced reply as part of the edge, player two
    // with nothing to do but pass, and charges the progress that makes.
    let SearchTransition::Complete { horizon_cost, .. } =
        SearchPosition::fork_after(&world, &pass(PlayerId(1)), 4096).unwrap()
    else {
        panic!("work limit");
    };
    assert_eq!(horizon_cost, 1);
}
