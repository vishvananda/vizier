//! Resume a resolved single-object movement choice through instruction staging.
use vizier_content_magic::{AbilityDefinition, TargetPredicate};
use vizier_rules::Program;

#[path = "resolution_evaluation_chosen_movement_prefix.rs"]
mod prefix;
pub(super) use prefix::{equivalent, try_rebuild};

pub(super) fn supports(definition: &AbilityDefinition, program: &Program) -> bool {
    if vizier_content_magic::chosen_attacking_program::supports(definition, program) {
        return true;
    }
    let Some(choice) = definition.resolution_object_choice.as_deref() else {
        return false;
    };
    choice.minimum == 1
        && choice.maximum == 1
        && !choice.reveal
        && choice.source_player == vizier_content_magic::TriggerPlayer::AbilityController
        && choice.chooser == vizier_content_magic::TriggerPlayer::AbilityController
        && matches!(&choice.predicate, TargetPredicate::SourceControllerPermanentTypes(types) if types.len() == 1)
        && definition.targets.is_empty()
        && vizier_content_magic::land_entry_return::decode(program).is_some()
}

#[cfg(test)]
#[path = "resolution_evaluation_chosen_movement_tests.rs"]
pub(in crate::game) mod tests;

#[cfg(test)]
pub(super) fn assert_chosen_movement_contract() {
    tests::empty_resolution_choice_completes_without_an_event_change();
    tests::return_commits_before_surveil_and_checkpoints_resume_once();
}
