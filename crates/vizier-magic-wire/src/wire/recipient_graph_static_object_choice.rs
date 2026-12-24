//! Wire admission for direct static-ability payment selections.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::{
    SemanticObjectChoiceOrigin, SemanticPendingObjectChoice, SemanticPendingSubject, Wired, invalid,
};

pub(super) fn validate(choice: &SemanticPendingObjectChoice) -> Wired<()> {
    match choice.subject {
        SemanticPendingSubject::ResolutionSpell(_)
        | SemanticPendingSubject::ResolutionAbility(_)
        | SemanticPendingSubject::ReturnEntry(_)
        | SemanticPendingSubject::SpecialAction(_) => Ok(()),
        SemanticPendingSubject::ActivatedAbility { .. } => {
            if choice.origin != SemanticObjectChoiceOrigin::Direct
                || choice.command_player != choice.decision_player
                || !choice.inspected.is_empty()
                || !choice.ordered_inspection.is_empty()
                || !choice.retained_candidates.is_empty()
            {
                return Err(invalid("graph.pending_object_choice.static_ability"));
            }
            Ok(())
        }
        SemanticPendingSubject::Cast(_)
        | SemanticPendingSubject::CastBack(_)
        | SemanticPendingSubject::CastFace { .. }
        | SemanticPendingSubject::RetainedResolutionAbility(_)
        | SemanticPendingSubject::TurnBoundary
        | SemanticPendingSubject::CombatDeclaration => {
            Err(invalid("graph.pending_object_choice.subject"))
        }
    }
}
