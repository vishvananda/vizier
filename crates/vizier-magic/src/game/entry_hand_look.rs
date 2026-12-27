//! "Look at an opponent's hand, then choose" as a permanent enters (rules
//! 614.12a and 701.20e). The look happens as soon as the opponent is named,
//! so the player knows the hand when the next question is asked.
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_content_magic::EntryValueKind;

use super::super::in_flight::InFlightAction;
use super::{EntryValueChoice, MagicCommandMeta, MagicEngine, MagicOutcome, TypedValue};
use crate::game::command::{BoundaryPlan, faulted};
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
    let outcome = engine.commit_plan(
        meta,
        source,
        BoundaryPlan {
            before: vec![event],
            ..BoundaryPlan::default()
        },
    );
    if !matches!(outcome, MagicOutcome::Committed(_)) {
        return Err(Box::new(outcome));
    }
    cursor
        .rebase(&engine.state)
        .map_err(|error| Box::new(faulted(error)))
}
