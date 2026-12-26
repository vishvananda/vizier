//! "Look at an opponent's hand, then choose" as a permanent enters (rules
//! 614.12a and 701.20e). The look happens as soon as the opponent is named,
//! so the player knows the hand when the next question is asked.
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_content_magic::EntryValueKind;

use super::super::in_flight::InFlightAction;
use super::{EntryValueChoice, MagicCommandMeta, MagicEngine, MagicOutcome, TypedValue};
use crate::game::EngineFault;
use crate::game::command::{BoundaryPlan, ResolutionAnswers, ResolutionDecision, faulted};
use crate::state::{ObjectReference, RulesSource};

/// Commit the look that the newest answer asks for and rebase the cursor on
/// the state that follows. One grant for each card of one hand.
pub(super) fn apply(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    cursor: &mut InFlightAction,
    choice: &EntryValueChoice,
    answer: Option<&TypedValue>,
) -> Result<(), Box<MagicOutcome>> {
    if choice.kind() != Some(EntryValueKind::LookedAtOpponent) {
        return Ok(());
    }
    let Some(TypedValue::Player(opponent)) = answer else {
        return Ok(());
    };
    let source = RulesSource::Object(ObjectReference::Live(cursor.subject.object()));
    let event = crate::game::knowledge::inspected_hand_mutation(
        &*engine,
        &source,
        cursor.decision_player,
        *opponent,
    )
    .map_err(|error| Box::new(faulted(error)))?;
    let Some(event) = event else {
        return Ok(());
    };
    let plan = BoundaryPlan {
        before: vec![event],
        ..BoundaryPlan::default()
    };
    // An entry inside a resolution commits as a pause of that resolution.
    let resolving = engine
        .state
        .active_flow_context()
        .map_err(|_| Box::new(faulted(EngineFault::StackObject)))?
        .flow()
        .stack
        .resolving
        .is_some();
    if !resolving {
        let outcome = engine.commit_plan(meta, source, plan);
        if !matches!(outcome, MagicOutcome::Committed(_)) {
            return Err(Box::new(outcome));
        }
        return cursor
            .rebase(&engine.state)
            .map_err(|error| Box::new(faulted(error)));
    }
    let pause = ResolutionDecision {
        subject: cursor.subject,
        player: cursor.decision_player,
        stage: cursor.stage.clone(),
        mana_abilities: Vec::new(),
        special_mana: Vec::new(),
        evaluation: cursor.evaluation.clone(),
        answers: ResolutionAnswers::default(),
    };
    let outcome = engine.commit_resolution_pause(meta, source, plan, pause);
    if !matches!(outcome, MagicOutcome::Committed(_)) {
        return Err(Box::new(outcome));
    }
    // The pause made a cursor of the state it left. It stays under the
    // command that began the resolution, and its evaluation is read again
    // from that state.
    let Some(mut next) = engine.in_flight.take() else {
        return Err(Box::new(faulted(EngineFault::InvalidInFlightCursor)));
    };
    next.meta = MagicCommandMeta {
        base_revision: next.meta.base_revision,
        ..cursor.meta
    };
    next.evaluation = Some(
        crate::game::resolution_evaluation::reread_entry_evaluation(engine, &next)
            .map_err(|error| Box::new(faulted(error)))?,
    );
    next.refresh_hash();
    *cursor = next;
    Ok(())
}
