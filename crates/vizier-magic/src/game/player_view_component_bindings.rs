//! Recipient component prompts are bound to exactly one continuation origin.
#![forbid(clippy::wildcard_enum_match_arm)]
use crate::{
    SemanticComponentChoiceOrigin, SemanticObjectReference, SemanticPendingComponentChoice,
    SemanticReferenceGraph, SemanticResolvingReference, SemanticValueChoiceSubject,
};

pub(super) fn origin_matches(
    graph: &SemanticReferenceGraph,
    pending: &SemanticPendingComponentChoice,
) -> bool {
    let contains_effect = |handle| graph.effects.iter().any(|effect| effect.id == handle);
    match pending.origin {
        SemanticComponentChoiceOrigin::OutsideGame(effect) => contains_effect(effect),
        SemanticComponentChoiceOrigin::EvaluatedDraw {
            effect,
            object,
            remaining_draws,
        } => {
            remaining_draws > 0
                && contains_effect(effect)
                && graph.stack.last().map(|entry| entry.object) == Some(object)
                && graph.resolving
                    == Some(SemanticResolvingReference::Object(
                        SemanticObjectReference::Present(object),
                    ))
        }
        SemanticComponentChoiceOrigin::Learn(subject) => {
            let (handle, spell) = match subject {
                SemanticValueChoiceSubject::Spell(handle) => (handle, true),
                SemanticValueChoiceSubject::Ability(handle) => (handle, false),
            };
            graph
                .stack
                .iter()
                .any(|row| row.object == handle && row.spell.is_some() == spell)
        }
    }
}
