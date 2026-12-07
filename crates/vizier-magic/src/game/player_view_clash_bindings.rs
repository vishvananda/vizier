//! Bind the public clash prompt to its exact typed choice domain.
#![forbid(clippy::wildcard_enum_match_arm)]
use crate::{
    MagicView, ObjectGroupChoiceKind, PlayerViewError, SemanticReferenceGraph, VisibleTarget,
};

pub(super) fn validate(
    view: &MagicView,
    graph: &SemanticReferenceGraph,
) -> Result<(), PlayerViewError> {
    use PlayerViewError::InconsistentFact as Wrong;
    let Some(choice) = &graph.pending_clash else {
        return Ok(());
    };
    if choice.opponent.is_none() {
        let decision = view
            .decision
            .as_ref()
            .ok_or(Wrong("decision.clash.opponent"))?;
        let [group] = decision.groups.as_slice() else {
            return Err(Wrong("decision.clash.groups"));
        };
        let expected = choice
            .opponents
            .iter()
            .copied()
            .map(VisibleTarget::Player)
            .collect::<Vec<_>>();
        if decision.subject != choice.decision_player
            || decision.authority != graph.viewer
            || group.minimum != 1
            || group.maximum != 1
            || group.ordered
            || group.allow_repeated
            || group.division_total.is_some()
            || group.candidates != expected
            || decision.options != expected
        {
            return Err(Wrong("decision.clash.opponent"));
        }
    } else {
        let decision = view
            .object_group
            .as_ref()
            .ok_or(Wrong("decision.clash.placement"))?;
        let current = choice
            .cards
            .iter()
            .find(|card| card.bottom.is_none())
            .ok_or(Wrong("decision.clash.cards"))?;
        if decision.subject != choice.decision_player
            || decision.authority != graph.viewer
            || current.player != choice.decision_player
            || decision.kind != ObjectGroupChoiceKind::LibrarySelection
            || decision.minimum != 0
            || decision.maximum != 1
            || decision.ordered
            || decision.cancelable
            || decision.mulligan_again_available.is_some()
            || !decision.prior_selections.is_empty()
            || decision.candidates != vec![current.handle.0]
        {
            return Err(Wrong("decision.clash.placement"));
        }
    }
    Ok(())
}
