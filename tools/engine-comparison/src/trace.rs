//! Compare every scripted priority pass at a common rules boundary, untimed.
use cantrip_engine::{Answer, Step};
use vizier_magic::MagicCommand;
use vizier_magic::state::{PhaseKind, StepKind};

#[derive(Debug, PartialEq, Eq)]
struct Boundary {
    turn: u64,
    step: Step,
    player: u32,
}

pub fn verify(
    vizier: &crate::vizier_driver::Transcript,
    cantrip: &crate::cantrip_driver::Transcript,
) -> usize {
    let mut ours = vizier.initial.clone();
    let mut theirs = cantrip.initial.fork_for_search();
    let mut a = Vec::new();
    let mut b = Vec::new();
    for (meta, command) in &vizier.commands {
        if matches!(command, MagicCommand::PassPriority) {
            let flow = ours.state().active_flow_context().unwrap();
            let turn = &flow.flow().turn;
            a.push(Boundary {
                turn: turn.ordinal,
                step: part(turn.phase, turn.step),
                player: meta.player.0 - 1,
            });
        }
        crate::accepted(&ours.submit(*meta, command.clone()));
        ours.experimental_trim_search_history();
    }
    for command in &cantrip.commands {
        if matches!(command.2, Answer::Pass) {
            b.push(Boundary {
                turn: u64::from(theirs.state.turn.number),
                step: theirs.state.turn.step(),
                player: u32::from(command.1.0),
            });
        }
        crate::cantrip_driver::submit(&mut theirs, command);
    }
    assert_eq!(
        a, b,
        "both engines must visit the same scripted priority boundaries"
    );
    assert_eq!(ours.state(), vizier.final_engine.state());
    assert_eq!(theirs.state, cantrip.final_game.state);
    a.len()
}

fn part(phase: PhaseKind, step: Option<StepKind>) -> Step {
    match (phase, step) {
        (PhaseKind::PrecombatMain, None) => Step::PrecombatMain,
        (PhaseKind::PostcombatMain, None) => Step::PostcombatMain,
        (_, Some(StepKind::Untap)) => Step::Untap,
        (_, Some(StepKind::Upkeep)) => Step::Upkeep,
        (_, Some(StepKind::Draw)) => Step::Draw,
        (_, Some(StepKind::BeginningOfCombat)) => Step::BeginCombat,
        (_, Some(StepKind::DeclareAttackers)) => Step::DeclareAttackers,
        (_, Some(StepKind::DeclareBlockers)) => Step::DeclareBlockers,
        (_, Some(StepKind::FirstStrikeCombatDamage | StepKind::CombatDamage)) => Step::CombatDamage,
        (_, Some(StepKind::EndOfCombat)) => Step::EndOfCombat,
        (_, Some(StepKind::End)) => Step::End,
        (_, Some(StepKind::Cleanup)) => Step::Cleanup,
        other => panic!("unsupported fixture boundary: {other:?}"),
    }
}
