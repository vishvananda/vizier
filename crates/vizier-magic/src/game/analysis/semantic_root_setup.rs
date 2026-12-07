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
    // A proved instruction continuation is already inside resolution. Running
    // SBAs here would destroy an Aura between destruction and reattachment
    // or retire a temporary copy before its resolving ability offers a cast.
    // Pending restoration below independently verifies its exact producer.
    let pending_resolution_play = graph.draw_cast_source.is_some();
    // A group can be requested after an instruction has already changed the
    // battlefield. The enclosing spell or ability is still resolving, so its
    // state-based actions have not happened yet. The group restoration below
    // must authenticate the producer and its continuation before use.
    let pending_resolution_group = graph.pending_object_group.as_ref().is_some_and(|choice| {
        matches!(
            choice.subject,
            crate::SemanticPendingSubject::ResolutionSpell(_)
                | crate::SemanticPendingSubject::ResolutionAbility(_)
                | crate::SemanticPendingSubject::RetainedResolutionAbility(_)
        )
    });
    let retained_voting = graph.pending_voting.as_ref().is_some_and(|choice| {
        matches!(
            choice.subject,
            crate::SemanticVotingSubject::RetainedSpell(_)
                | crate::SemanticVotingSubject::RetainedAbility(_)
        )
    });
    let retained_attachment = graph
        .pending_object_group
        .as_ref()
        .zip(graph.stack.last())
        .is_some_and(|(choice, entry)| {
            choice.subject == crate::SemanticPendingSubject::ResolutionSpell(entry.object)
                && setup.engine().stack_objects().last().is_some_and(|object| {
                    crate::game::resolution_evaluation::optional_equipment::host(
                        setup.engine(),
                        *object,
                    )
                    .is_some()
                })
        });
    if (graph.pending
        && graph.resolving.is_some()
        && (pending_resolution_play
            || pending_resolution_group
            || retained_voting
            || retained_attachment
            || graph.stack.last().is_some_and(|entry| {
                entry
                    .references
                    .triggered
                    .as_ref()
                    .and_then(|trigger| setup.engine().pack.catalog().ability(trigger.definition))
                    .is_some_and(|ability| {
                        let catalog = setup.engine().pack.catalog();
                        crate::game::cipher::is_trigger(catalog, ability)
                        || ability
                            .programs
                            .resolution
                            .and_then(|id| catalog.program(id))
                            .is_some_and(|program| {
                                vizier_content_magic::attached_destroy_damage_program::is_reattachment(
                                    program,
                                )
                            })
                    })
            })))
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

pub(super) fn pending_resolution_ability(
    graph: &SemanticReferenceGraph,
    handle: AnalysisHandle,
) -> bool {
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
