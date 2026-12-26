//! Dispatch mandatory evaluated object choices to their single resolution owner.
use super::ObjectChoiceContext;
use crate::game::in_flight::InFlightAction;
use crate::game::{EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome};
use vizier_core::ObjectId;

pub(super) fn finish(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    context: ObjectChoiceContext,
    source: Option<ObjectId>,
    selected: Option<ObjectId>,
    cursor: &InFlightAction,
) -> MagicOutcome {
    if context == ObjectChoiceContext::CloakSubset {
        return crate::game::resolution_evaluation::cloak_subset::resume(
            engine,
            meta,
            source.expect("cloak source"),
            selected,
            cursor,
        );
    }
    if context == ObjectChoiceContext::EvaluatedEntryCopy {
        return crate::game::resolution_evaluation::entry_copy::finish(
            engine,
            meta,
            source.expect("evaluated entry source"),
            selected,
            cursor,
        );
    }
    if context == ObjectChoiceContext::CipherEncode {
        return crate::game::resolution_evaluation::cipher::finish(
            engine,
            meta,
            source.expect("cipher source"),
            selected,
            cursor,
        );
    }
    let resume = match context {
        ObjectChoiceContext::Destruction => crate::game::resolution_evaluation::destruction::resume,
        ObjectChoiceContext::Blight => crate::game::resolution_evaluation::resume_blight,
        ObjectChoiceContext::Populate => crate::game::resolution_evaluation::resume_populate,
        ObjectChoiceContext::Prevention => crate::game::resolution_evaluation::resume_source,
        _ => return crate::game::command::faulted(EngineFault::DecisionRouting),
    };
    resume(
        engine,
        meta,
        source.expect("evaluated source"),
        selected.expect("mandatory object choice"),
        cursor,
    )
}

/// Recognize the live evaluated request before routing its answer.
pub(super) fn context(
    engine: &MagicEngine,
    object: ObjectId,
    candidates: &[ObjectId],
    chosen: &[ObjectId],
    mandatory_choice: bool,
) -> Option<ObjectChoiceContext> {
    let matches = |expected: Option<Vec<ObjectId>>| expected.as_deref() == Some(candidates);
    if chosen.is_empty()
        && matches(crate::game::resolution_evaluation::cipher::candidates(
            engine, object,
        ))
    {
        return Some(ObjectChoiceContext::CipherEncode);
    }
    if crate::game::resolution_evaluation::discover_instruction(engine).is_some()
        && chosen.is_empty()
        && matches(crate::game::cascade::current_candidates(engine, object))
    {
        return Some(ObjectChoiceContext::CascadeCast);
    }
    if matches(crate::game::resolution_evaluation::random_hand_life_candidates(engine, object)) {
        return Some(ObjectChoiceContext::RandomHandLifePayment);
    }
    if chosen.is_empty()
        && matches(
            crate::game::resolution_evaluation::draw_cast::current_candidates(engine, object),
        )
    {
        // A cast that the player must make has no decline.
        if !mandatory_choice && crate::game::resolution_evaluation::draw_cast::must_cast(engine) {
            return None;
        }
        return Some(ObjectChoiceContext::SuspendCast);
    }
    if matches(
        crate::game::resolution_evaluation::cloak_subset::current_candidates(
            engine, object, chosen,
        ),
    ) {
        return Some(ObjectChoiceContext::CloakSubset);
    }
    if chosen.is_empty()
        && crate::game::resolution_evaluation::entry_copy::current(engine, object)
            .is_some_and(|(_, offered)| offered == candidates)
    {
        return Some(ObjectChoiceContext::EvaluatedEntryCopy);
    }
    if !mandatory_choice {
        return None;
    }
    if crate::game::resolution_evaluation::destruction::current_choice(engine, object)
        .is_some_and(|(_, expected)| super::same_candidate_set(&expected, candidates))
    {
        return Some(ObjectChoiceContext::Destruction);
    }

    if chosen.is_empty()
        && matches(crate::game::resolution_evaluation::blight_candidates(
            engine, object,
        ))
    {
        return Some(ObjectChoiceContext::Blight);
    }
    if chosen.is_empty()
        && matches(crate::game::resolution_evaluation::populate_candidates(
            engine, object,
        ))
    {
        return Some(ObjectChoiceContext::Populate);
    }
    if chosen.is_empty()
        && matches(crate::game::resolution_evaluation::source_candidates(
            engine, object,
        ))
    {
        return Some(ObjectChoiceContext::Prevention);
    }
    matches(crate::game::resolution_evaluation::discard_candidates(
        engine, object, chosen,
    ))
    .then_some(ObjectChoiceContext::Discard)
}
