//! A captured requirement is evaluated by the canonical global block search.
use super::MagicEngine;
use crate::state::{
    EffectKind, ObjectReference, RuleQueryKind, RuleTag, RulesSource, TypedValue, duration_active,
};
use vizier_core::ObjectId;

pub(super) const BLOCK_SOURCE_IF_ABLE: RuleTag = RuleTag(67);

pub(super) fn requirement_count(
    engine: &MagicEngine,
    blocker: ObjectId,
    attacker: ObjectId,
) -> usize {
    engine
        .state
        .active_effects()
        .filter(|(_, effect)| {
            matches!(&effect.kind, EffectKind::Query(query)
            if query.kind == RuleQueryKind::Requirement && query.query == BLOCK_SOURCE_IF_ABLE
                && query.predicate.is_none() && query.priority == 0)
                && effect.source == RulesSource::Object(ObjectReference::Live(attacker))
                && effect.captured.as_slice()
                    == [TypedValue::Object(ObjectReference::Live(blocker))]
                && duration_active(&engine.state, &effect.duration)
        })
        .count()
}

#[cfg(test)]
#[path = "provoke_tests.rs"]
pub(in crate::game) mod tests;
