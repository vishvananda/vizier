use vizier_content_magic::TargetPredicate;
use vizier_core::{ObjectId, PlayerId};

use super::{MagicEngine, TargetingContext, context_predicate_matches, target_is_present};
use crate::state::ObjectReference;

/// Evaluate a non-targeted object cost against its source-dependent predicate.
pub(in crate::game) fn cost_object_matches(
    engine: &MagicEngine,
    predicate: &TargetPredicate,
    source_controller: PlayerId,
    source: &ObjectReference,
    object: ObjectId,
) -> bool {
    let engine = engine.rules_query();
    let target = crate::state::TargetRef::Object(object);
    let predicate = match predicate {
        TargetPredicate::SameController(individual) => individual.as_ref(),
        predicate => predicate,
    };
    engine.reference_object(source).is_some()
        && target_is_present(engine, &target)
        && context_predicate_matches(
            engine,
            crate::game::text_words::target_predicate(engine, source, predicate),
            source_controller,
            source,
            None,
            &target,
            TargetingContext::default(),
        )
}
