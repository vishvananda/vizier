use super::*;
use crate::state::{PhaseKind, StepKind};

fn pending(twin: bool) -> MagicEngine {
    let mut live = engine(twin);
    let cards = live
        .objects_in(live.location(ZoneKind::Library, Some(PlayerId(1))))
        .to_vec();
    for card in cards {
        move_card(&mut live, card, ZoneKind::Hand);
    }
    super::timing::reach(&mut live, 1, PhaseKind::Ending, Some(StepKind::End));
    assert!(matches!(
        super::super::simulation_stack_root::submit(
            &mut live,
            PlayerId(1),
            MagicCommand::PassPriority
        )
        .unwrap(),
        MagicOutcome::Committed(_)
    ));
    let before = live.observe_for_simulation(PlayerId(2)).unwrap();
    assert!(matches!(
        super::super::simulation_stack_root::submit(
            &mut live,
            PlayerId(2),
            MagicCommand::PassPriority
        )
        .unwrap(),
        MagicOutcome::SuspendedObjectGroup(_)
    ));
    // The final pass has not committed. Its private cleanup cursor cannot alter
    // the other recipient's complete observation or admission.
    assert_eq!(live.observe_for_simulation(PlayerId(2)).unwrap(), before);
    live
}

#[test]
fn simulation_cleanup_reimports_and_resumes_a_different_players_transaction() {
    let mut live = pending(false);
    let world = position(&live);
    let root = live.simulation_root(PlayerId(1)).unwrap();
    let cleanup = root.observation().cleanup.as_ref().unwrap();
    assert_eq!(
        (cleanup.minimum, cleanup.maximum, cleanup.candidates.len()),
        (2, 2, 9)
    );
    let original = live.in_flight.as_ref().unwrap().meta;
    assert_eq!(original.player, PlayerId(2));
    let action = world.legal_actions(128).unwrap().actions.into_iter().find(|action| {
        matches!(&action.kind, SimulationActionKind::SelectCards(cards) if cards.len() == 2)
    }).unwrap();
    let dispatched = crate::game::test_support::dispatch(
        &root,
        &live,
        &action,
        (ActorId(1), ClientCommandId(99_999)),
    );
    let crate::game::test_support::Dispatch::Command(meta, _) = &dispatched else {
        panic!("a selection is a command");
    };
    assert_eq!(meta.player, PlayerId(1));
    assert_eq!(meta.actor, ActorId(1));
    assert_eq!(meta.command_id, original.command_id);
    assert_eq!(meta.base_revision, original.base_revision);
    assert!(matches!(
        live.submit_dispatch(dispatched),
        MagicOutcome::Committed(_)
    ));
    let child = apply(&world, &action);
    for viewer in [PlayerId(1), PlayerId(2)] {
        assert_eq!(
            child.engine.observe_for_simulation(viewer).unwrap(),
            live.observe_for_simulation(viewer).unwrap()
        );
    }
    let view = child.observe(PlayerId(1));
    assert_eq!(view.players[0].hand_size, 7);
    assert_eq!(view.players[0].graveyard.len(), 2);
    assert_eq!(view.turn.ordinal, 2);
    assert_eq!(view.turn.step, Some(StepKind::Upkeep));
    assert!(live.in_flight.is_none());
    assert!(root.command(&live, &action).is_err());
}

#[test]
fn simulation_cleanup_hidden_twins_have_identical_observation_and_options() {
    let left = pending(false);
    let right = pending(true);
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
        a.legal_actions(128).unwrap().actions,
        b.legal_actions(128).unwrap().actions
    );
}

#[test]
fn simulation_cleanup_rejects_forged_cardinality_candidates_and_subject() {
    let live = pending(false);
    let observed = live.observe_for_simulation(PlayerId(1)).unwrap();
    let hypothesis = true_hypothesis(&live, PlayerId(1), 31);
    for malformed in 0..4 {
        let mut changed = observed.clone();
        let cleanup = changed.cleanup.as_mut().unwrap();
        match malformed {
            0 => cleanup.player = PlayerId(2),
            1 => cleanup.candidates[0] = AnalysisHandle(u64::MAX),
            2 => cleanup.candidates[1] = cleanup.candidates[0],
            _ => {
                cleanup.minimum = 3;
                cleanup.maximum = 3;
            }
        }
        assert!(
            ObservedSimulationPosition::import(live.pack.clone(), changed)
                .and_then(|root| root.materialize(&hypothesis))
                .is_err()
        );
    }
}
