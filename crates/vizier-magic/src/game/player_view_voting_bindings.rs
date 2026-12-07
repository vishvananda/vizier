//! Bind voting prompts to the complete public alternative list.
#![forbid(clippy::wildcard_enum_match_arm)]
use crate::{MagicView, ObjectGroupChoiceKind, PlayerViewError, SemanticReferenceGraph};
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
            || decision.minimum != 1
            || decision.maximum != 1
            || decision.ordered
            || decision.cancelable
            || !decision.prior_selections.is_empty()
            || decision.candidates
                != choice
                    .objects
                    .iter()
                    .map(|handle| handle.0)
                    .collect::<Vec<_>>()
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
