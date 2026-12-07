use super::test_support::{CARDS, setup_battlefield};
use super::*;
use crate::state::{ObjectRole, PhaseKind, ScheduledPart, StepKind};
use vizier_core::{MatchId, PlayerId};

pub(super) fn second_main_boundary_observes_only_tapped_current_controller_sources() {
    const SUBJECT: &str = "00000000-0000-4000-8000-000000009930";
    let cards = format!(
        "{CARDS}\n{}",
        r#"{"oracle_id":"00000000-0000-4000-8000-000000009930","name":"Generic Survival Observer","layout":"normal","type_line":"Creature","oracle_text":"Survival — At the beginning of your second main phase, if this creature is tapped, you gain 2 life.","power":"2","toughness":"3","keywords":["Survival"]}"#
    );
    let (mut engine, _, _, first, second) = setup_battlefield(
        MatchId(*b"survival-phase-1"),
        &cards,
        &[SUBJECT],
        &[SUBJECT],
    );
    for (active, tapped, phased_out, part, expected) in [
        (
            PlayerId(1),
            true,
            false,
            ScheduledPart::Phase(PhaseKind::PostcombatMain),
            1,
        ),
        (
            PlayerId(1),
            false,
            false,
            ScheduledPart::Phase(PhaseKind::PostcombatMain),
            0,
        ),
        (
            PlayerId(1),
            true,
            true,
            ScheduledPart::Phase(PhaseKind::PostcombatMain),
            0,
        ),
        (
            PlayerId(2),
            true,
            false,
            ScheduledPart::Phase(PhaseKind::PostcombatMain),
            0,
        ),
        (
            PlayerId(1),
            true,
            false,
            ScheduledPart::Phase(PhaseKind::PrecombatMain),
            0,
        ),
        (
            PlayerId(1),
            true,
            false,
            ScheduledPart::Step(StepKind::EndOfCombat),
            0,
        ),
    ] {
        let ObjectRole::Permanent(permanent) =
            &mut engine.state.objects_mut().get_mut(first[0]).unwrap().role
        else {
            panic!("permanent");
        };
        permanent.tapped = tapped;
        permanent.phased_out = phased_out;
        let transition = boundary::BoundaryTransition {
            occurrences: smallvec::smallvec![boundary::BoundaryOccurrence {
                edge: boundary::BoundaryEdge::Start,
                part,
                turn: engine.active_flow().turn.turn,
                active_player: Some(active),
            }],
        };
        let mut observed = Vec::new();
        triggers::collect_boundary_triggers(
            engine.rules_query(),
            triggers::BoundaryTriggerObservation {
                transition: &transition,
                caused_by: engine.state.next_event,
                turn_start: None,
            },
            &mut observed,
        )
        .expect("boundary triggers");
        assert_eq!(observed.len(), expected);
        if expected == 1 {
            assert_eq!(observed[0].controller, PlayerId(1));
            assert_eq!(
                observed[0].source,
                crate::state::ObjectReference::Live(first[0])
            );
            assert_ne!(
                observed[0].source,
                crate::state::ObjectReference::Live(second[0])
            );
        }
    }
}
