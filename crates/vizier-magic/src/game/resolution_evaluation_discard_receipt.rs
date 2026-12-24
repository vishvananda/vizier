//! Bind what the effects of this resolution discarded, for the instructions
//! that follow (rules 603.12 and 701.9).
#![forbid(clippy::wildcard_enum_match_arm)]

use crate::game::{EngineFault, MagicEngine};
use crate::state::{
    CommittedEvent, DiscardCause, EvaluationValue, MagicEventKind, ObjectReference,
    ProgramEvaluation, ZoneKind, ZoneMoveReason,
};

/// Add this step's discards to the captures the program declares. A card in a
/// hidden zone is counted and is not collected (rule 701.9c). The work is one
/// pass over the events of the step.
pub(super) fn observe(
    engine: &MagicEngine,
    evaluation: &mut ProgramEvaluation,
    events: &[CommittedEvent],
) -> Result<(), EngineFault> {
    let program = engine
        .pack
        .catalog()
        .program(evaluation.program)
        .ok_or(EngineFault::AbilityProgram)?;
    let declares = |tag: u16| program.captures.iter().any(|capture| capture.tag == tag);
    let counted = declares(vizier_rules::DISCARDED_COUNT_CAPTURE);
    let collected = declares(vizier_rules::DISCARDED_CARDS_CAPTURE);
    if !counted && !collected {
        return Ok(());
    }
    let discards = events
        .iter()
        .filter_map(|event| {
            if let MagicEventKind::ZoneChanged(batch) = &event.kind {
                Some(batch.transitions.as_slice())
            } else {
                None
            }
        })
        .flatten()
        .filter(|transition| transition.reason == ZoneMoveReason::Discard(DiscardCause::Effect))
        .collect::<Vec<_>>();
    let captures = &mut evaluation.continuation.state.captures;
    if counted {
        let count = i64::try_from(discards.len()).map_err(|_| EngineFault::ProgramEvaluation)?;
        let entry = captures
            .entry(vizier_rules::DISCARDED_COUNT_CAPTURE)
            .or_insert(EvaluationValue::Int(0));
        let EvaluationValue::Int(total) = entry else {
            return Err(EngineFault::ProgramEvaluation);
        };
        *total = total
            .checked_add(count)
            .ok_or(EngineFault::ProgramEvaluation)?;
    }
    if collected {
        let regions = &engine.active_game().regions;
        let public = discards
            .iter()
            .flat_map(|transition| &transition.successors)
            .filter(|successor| {
                regions
                    .get(successor.object.location.region)
                    .is_some_and(|region| {
                        matches!(
                            region.kind,
                            ZoneKind::Graveyard | ZoneKind::Exile | ZoneKind::Battlefield
                        )
                    })
            })
            .map(|successor| ObjectReference::Live(successor.object.id));
        let entry = captures
            .entry(vizier_rules::DISCARDED_CARDS_CAPTURE)
            .or_insert(EvaluationValue::ObjectSet(Vec::new()));
        let EvaluationValue::ObjectSet(cards) = entry else {
            return Err(EngineFault::ProgramEvaluation);
        };
        cards.extend(public);
        if cards.len() > usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS) {
            return Err(EngineFault::ProgramEvaluation);
        }
    }
    Ok(())
}
