//! Finish the independent root at its observed decision boundary.
#![forbid(clippy::wildcard_enum_match_arm)]

use super::{AnalysisHandle, MagicEngine, SemanticReferenceGraph, SemanticSetup, SimulationError};

pub(super) fn setup_error(_: crate::game::semantic_setup::SemanticSetupError) -> SimulationError {
    SimulationError::Construction
}

pub(super) fn finish_setup(
    setup: SemanticSetup,
    graph: &SemanticReferenceGraph,
) -> Result<MagicEngine, SimulationError> {
    // State-based actions ignore what happens during a resolution (rule
    // 704.4). Here they would destroy an Aura between destruction and
    // reattachment, or a creature that an earlier instruction weakened. The
    // pending restoration below independently verifies the exact producer.
    if (graph.pending && graph.resolving.is_some())
        || return_waits(graph)
        || graph.pending_legend_rule.is_some()
        || graph.pending_death_replacement.is_some()
        || graph.pending_destruction_protection.is_some()
        || graph.pending_object_group.as_ref().is_some_and(|choice| {
            choice.subject == crate::SemanticPendingSubject::CombatDeclaration
        })
    {
        setup.finish_at_observed_boundary().map_err(setup_error)
    } else if graph
        .stack
        .iter()
        .any(|entry| pending_resolution_ability(graph, entry.object))
    {
        setup.finish_with_pending_modal().map_err(setup_error)
    } else {
        setup.finish().map_err(setup_error)
    }
}

/// Whether a return from temporary exile waits for an answer. Its question
/// comes before every state-based action, and a settled boundary would ask it
/// again without the recorded answers.
fn return_waits(graph: &SemanticReferenceGraph) -> bool {
    let waits = |subject: crate::SemanticPendingSubject| {
        matches!(subject, crate::SemanticPendingSubject::ReturnEntry(_))
    };
    graph
        .pending_targets
        .as_ref()
        .is_some_and(|choice| waits(choice.subject))
        || graph
            .pending_variables
            .as_ref()
            .is_some_and(|choice| waits(choice.subject))
        || graph
            .pending_object_choice
            .as_ref()
            .is_some_and(|choice| waits(choice.subject))
        || graph
            .pending_object_group
            .as_ref()
            .is_some_and(|choice| waits(choice.subject))
        // An entry value names the card itself, which waits in exile.
        || graph.pending_entry_values.as_ref().is_some_and(|values| {
            values.effect_entry && !graph.stack.iter().any(|entry| entry.object == values.spell)
        })
}

fn pending_resolution_ability(graph: &SemanticReferenceGraph, handle: AnalysisHandle) -> bool {
    graph.pending_modes.as_ref().is_some_and(|modes| {
        modes.subject == crate::SemanticPendingSubject::ResolutionAbility(handle)
    }) || graph.pending_targets.as_ref().is_some_and(|targets| {
        targets.subject == crate::SemanticPendingSubject::ResolutionAbility(handle)
    }) || graph.pending_variables.as_ref().is_some_and(|variables| {
        variables.subject == crate::SemanticPendingSubject::ResolutionAbility(handle)
    }) || graph.pending_object_choice.as_ref().is_some_and(|choice| {
        choice.subject == crate::SemanticPendingSubject::ResolutionAbility(handle)
    }) || graph.pending_object_group.as_ref().is_some_and(|choice| {
        choice.subject == crate::SemanticPendingSubject::ResolutionAbility(handle)
    }) || graph
        .pending_voting
        .as_ref()
        .is_some_and(|choice| choice.subject == crate::SemanticVotingSubject::Ability(handle))
        || graph.pending_clash.as_ref().is_some_and(|choice| {
            choice.subject == crate::SemanticPendingSubject::ResolutionAbility(handle)
        })
        || graph
            .pending_public_library_piles
            .as_ref()
            .is_some_and(|choice| {
                choice.subject == crate::SemanticPendingSubject::ResolutionAbility(handle)
            })
        || graph.pending_text_word.as_ref().is_some_and(|choice| {
            choice.subject == crate::SemanticPendingSubject::ResolutionAbility(handle)
        })
        || graph.pending_tap_state.as_ref().is_some_and(|choice| {
            choice.subject == crate::SemanticPendingSubject::ResolutionAbility(handle)
        })
        || graph.pending_payment.as_ref().is_some_and(|payment| {
            payment.subject == crate::SemanticPendingSubject::ResolutionAbility(handle)
        })
}
