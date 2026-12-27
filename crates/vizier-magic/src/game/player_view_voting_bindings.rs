//! Bind voting prompts to the complete public alternative list.
#![forbid(clippy::wildcard_enum_match_arm)]
use crate::{
    MagicView, ObjectGroupChoiceKind, PlayerViewError, SemanticPendingVoting,
    SemanticReferenceGraph,
};
use std::collections::BTreeSet;
pub(super) fn validate(
    view: &MagicView,
    graph: &SemanticReferenceGraph,
) -> Result<(), PlayerViewError> {
    use PlayerViewError::InconsistentFact as Wrong;
    let Some(choice) = &graph.pending_voting else {
        return Ok(());
    };
    if choice.values.is_empty() {
        let decision = view
            .object_group
            .as_ref()
            .ok_or(Wrong("decision.voting.objects"))?;
        if decision.subject != choice.decision_player
            || decision.authority != graph.viewer
            || decision.kind != ObjectGroupChoiceKind::LibrarySelection
            || decision.minimum > 1
            || decision.maximum != 1
            || decision.ordered
            || decision.cancelable
            || !decision.prior_selections.is_empty()
            || !offers(view, choice, &decision.candidates)
        {
            return Err(Wrong("decision.voting.objects"));
        }
    } else {
        let decision = view
            .value_choice
            .as_ref()
            .ok_or(Wrong("decision.voting.values"))?;
        if !choice.objects.is_empty()
            || decision.subject != choice.decision_player
            || decision.authority != graph.viewer
            || decision.candidates != choice.values
        {
            return Err(Wrong("decision.voting.values"));
        }
    }
    Ok(())
}

/// The voter is offered every object of the vote. A player who chooses one
/// object of their own and one other object is offered one of those two sides,
/// which the public controllers name. Linear in the objects and permanents.
fn offers(view: &MagicView, choice: &SemanticPendingVoting, candidates: &[u64]) -> bool {
    let all = choice.objects.iter().map(|handle| handle.0);
    if all.clone().eq(candidates.iter().copied()) {
        return true;
    }
    let own = view
        .battlefield
        .iter()
        .filter(|row| row.controller == choice.decision_player)
        .map(|row| row.handle)
        .collect::<BTreeSet<_>>();
    !candidates.is_empty()
        && [true, false].into_iter().any(|side| {
            all.clone()
                .filter(|object| own.contains(object) == side)
                .eq(candidates.iter().copied())
        })
}
