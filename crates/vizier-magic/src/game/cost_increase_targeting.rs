use super::in_flight::{InFlightAction, InFlightStage, InFlightSubject};
use crate::state::StackChoices;
use crate::state::TargetRef;
use vizier_core::ObjectId;

pub(super) fn subject_target_choices(
    in_flight: Option<&InFlightAction>,
    subject: InFlightSubject,
) -> Option<&StackChoices> {
    let action = in_flight.filter(|action| action.subject == subject)?;
    match &action.stage {
        InFlightStage::Targets { choices, .. } | InFlightStage::Payment(choices) => Some(choices),
        _ => None,
    }
}

pub(super) fn choices_target_source(choices: Option<&StackChoices>, source: ObjectId) -> bool {
    let Some(choices) = choices else {
        return false;
    };
    let targets = choices.targets().filter_map(|target| match target {
        TargetRef::Object(target) => Some(*target),
        TargetRef::Player(_) | TargetRef::Team(_) => None,
    });
    targets_include_source(targets, &source)
}

fn targets_include_source<T: PartialEq>(mut targets: impl Iterator<Item = T>, source: &T) -> bool {
    targets.any(|target| &target == source)
}

#[cfg(test)]
pub(super) fn assert_targeted_cost_modifier_matches_only_the_selected_source_object() {
    assert!(targets_include_source([4, 9, 12].into_iter(), &9));
    assert!(!targets_include_source([4, 12].into_iter(), &9));
    assert!(!targets_include_source(std::iter::empty(), &9));
}
