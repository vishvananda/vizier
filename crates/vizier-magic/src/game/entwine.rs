//! All selected modes imply the optional additional cost (CR 702.42).
use super::{MagicEngine, in_flight::InFlightSubject};
use crate::state::StackChoices;
use vizier_content_magic::EntwineDefinition;

pub(super) fn has_cost(engine: &MagicEngine, subject: InFlightSubject) -> bool {
    engine
        .ability_for_subject(subject)
        .and_then(|ability| ability.mode_choice.as_ref())
        .is_some_and(|choice| choice.entwine.is_some())
}

pub(super) fn selected_cost<'a>(
    engine: &'a MagicEngine,
    subject: InFlightSubject,
    choices: &StackChoices,
) -> Option<&'a EntwineDefinition> {
    let choice = engine.ability_for_subject(subject)?.mode_choice.as_ref()?;
    selected_mode_cost(choice, choices)
}

pub(in crate::game) fn selected_mode_cost<'a>(
    choice: &'a vizier_content_magic::ModeChoiceDefinition,
    choices: &StackChoices,
) -> Option<&'a EntwineDefinition> {
    super::decision_modes::valid_choice(Some(choice), &choices.modes).then_some(())?;
    (choices.modes.len() == choice.modes.len()).then_some(())?;
    choice.entwine.as_ref()
}

#[cfg(test)]
#[path = "entwine_tests.rs"]
pub(crate) mod tests;
