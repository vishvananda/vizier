use super::*;
use crate::ManaPaymentChoice;
use crate::state::{MagicEventKind, ObjectRole};

fn stacked(twin: bool) -> MagicEngine {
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
    let extras = live
        .objects_in(live.location(ZoneKind::Library, Some(PlayerId(1))))
        .iter()
        .filter(|card| live.card_definition(**card) == Some(forest))
        .take(2)
        .copied()
        .collect::<Vec<_>>();
    let mut last = None;
    for card in extras {
        last = Some(move_card(&mut live, card, ZoneKind::Battlefield));
    }
    let object = last.unwrap();
    let ObjectRole::Permanent(before) = &live.rules_query().object(object).unwrap().role else {
        panic!("land");
    };
    let mut after = before.clone();
    after.tapped = true;
    let event = MagicEventKind::PermanentChanged {
        object,
        before: before.clone(),
        after,
        tapped_by: None,
    };
    super::super::materialize::setup_commit(&mut live, vec![event]).unwrap();
    let card = live.objects_in(live.location(ZoneKind::Hand, Some(PlayerId(1))))[0];
    assert!(matches!(
        super::super::simulation_stack_root::submit(
            &mut live,
            PlayerId(1),
            MagicCommand::CastSpell { object: card }
        )
        .unwrap(),
        MagicOutcome::SuspendedPayment(_)
    ));
    assert!(matches!(
        super::super::simulation_stack_root::choose_payment(
            &mut live,
            PlayerId(1),
            ManaPaymentChoice::auto_pay()
        )
        .unwrap(),
        MagicOutcome::Committed(_)
    ));
    live
}

fn imported(live: &MagicEngine, viewer: PlayerId) -> HypotheticalPosition {
    let observed = live.observe_for_simulation(viewer).unwrap();
    ObservedSimulationPosition::import(live.pack.clone(), observed)
        .unwrap()
        .materialize(&true_hypothesis(live, viewer, 53))
        .unwrap()
}

fn equal_views(live: &MagicEngine, world: &HypotheticalPosition) {
    for viewer in [PlayerId(1), PlayerId(2)] {
        assert_eq!(
            world.engine.observe_for_simulation(viewer).unwrap(),
            live.observe_for_simulation(viewer).unwrap()
        );
    }
}

#[test]
fn simulation_stack_replays_cast_payment_and_real_resolution() {
    for viewer in [PlayerId(1), PlayerId(2)] {
        let mut live = stacked(false);
        let mut world = imported(&live, viewer);
        equal_views(&live, &world);
        let observed = live.observe_for_simulation(viewer).unwrap();
        assert_eq!(observed.stack.len(), 1);
        assert_eq!(
            observed
                .battlefield
                .iter()
                .filter(|card| card.facts.tapped)
                .count(),
            3
        );
        assert_eq!(
            observed
                .battlefield
                .iter()
                .filter(|card| !card.facts.tapped)
                .count(),
            1
        );
        assert_eq!(
            observed
                .players
                .iter()
                .find(|p| p.id == PlayerId(1))
                .unwrap()
                .spells_cast,
            1
        );
        for _ in 0..2 {
            let player = world.actor();
            let action = SimulationAction {
                player,
                kind: SimulationActionKind::Pass,
            };
            assert!(matches!(
                super::super::simulation_stack_root::submit(
                    &mut live,
                    player,
                    MagicCommand::PassPriority
                )
                .unwrap(),
                MagicOutcome::Committed(_)
            ));
            world = apply(&world, &action);
            equal_views(&live, &world);
            if !live.stack_objects().is_empty() {
                equal_views(&live, &imported(&live, viewer));
            }
        }
        assert!(world.observe(viewer).stack.is_empty());
        assert!(
            world
                .observe(viewer)
                .battlefield
                .iter()
                .any(|card| card.power == Some(2))
        );
    }
}

#[test]
fn simulation_stack_hidden_twins_keep_complete_observation_equal() {
    let left = stacked(false);
    let right = stacked(true);
    for viewer in [PlayerId(1), PlayerId(2)] {
        assert_eq!(
            left.observe_for_simulation(viewer).unwrap(),
            right.observe_for_simulation(viewer).unwrap()
        );
        let a = imported(&left, viewer);
        let b = imported(&right, viewer);
        assert_eq!(a.information_key(viewer), b.information_key(viewer));
        assert_eq!(
            a.legal_actions(64).unwrap().actions,
            b.legal_actions(64).unwrap().actions
        );
    }
}

#[test]
fn simulation_stack_rejects_missing_identity_wrong_caster_and_unpayable_history() {
    let live = stacked(false);
    let observation = live.observe_for_simulation(PlayerId(1)).unwrap();
    let hypothesis = true_hypothesis(&live, PlayerId(1), 59);
    let mut wrong = observation.clone();
    wrong.stack[0].controller = PlayerId(2);
    assert!(matches!(
        ObservedSimulationPosition::import(live.pack.clone(), wrong),
        Err(SimulationError::UnsupportedTiming)
    ));
    let mut wrong = observation.clone();
    wrong.stack[0].handle = AnalysisHandle(u64::MAX);
    assert!(matches!(
        ObservedSimulationPosition::import(live.pack.clone(), wrong),
        Err(SimulationError::InvalidObservation)
    ));
    let mut wrong = observation;
    for card in &mut wrong.battlefield {
        card.facts.tapped = false;
    }
    let root = ObservedSimulationPosition::import(live.pack.clone(), wrong).unwrap();
    assert!(matches!(
        root.materialize(&hypothesis),
        Err(SimulationError::Construction)
    ));
}

#[test]
fn simulation_freshly_resolved_creature_cannot_attack_after_reimport() {
    let mut live = stacked(false);
    for _ in 0..2 {
        let player = live
            .observe_for_simulation(PlayerId(1))
            .unwrap()
            .timing
            .priority_holder
            .unwrap();
        super::super::simulation_stack_root::submit(&mut live, player, MagicCommand::PassPriority)
            .unwrap();
    }
    let bears = live.pack.id_for_oracle(BEARS).unwrap();
    let observed = live.observe_for_simulation(PlayerId(1)).unwrap();
    let creature = observed
        .battlefield
        .iter()
        .find(|card| card.facts.identity == crate::AnalysisIdentity::Card(bears))
        .unwrap();
    assert!(!creature.controlled_since_turn_start);
    for _ in 0..4 {
        let world = imported(&live, PlayerId(1));
        equal_views(&live, &world);
        let player = world.actor();
        let action = SimulationAction {
            player,
            kind: SimulationActionKind::Pass,
        };
        let child = apply(&world, &action);
        super::super::simulation_stack_root::submit(&mut live, player, MagicCommand::PassPriority)
            .unwrap();
        equal_views(&live, &child);
    }
    assert_eq!(
        live.active_flow().turn.step,
        Some(crate::state::StepKind::DeclareAttackers)
    );
    let world = imported(&live, PlayerId(1));
    let actions = world.legal_actions(32).unwrap();
    assert!(actions.complete);
    assert!(actions.actions.iter().all(|action| !matches!(&action.kind,SimulationActionKind::Attack {attackers,..} if !attackers.is_empty())));
    let root = live.simulation_root(PlayerId(1)).unwrap();
    for action in actions.actions {
        assert!(
            root.prepare_dispatch(&live, &action, (ActorId(1), ClientCommandId(90000)))
                .is_ok()
        );
    }
}
