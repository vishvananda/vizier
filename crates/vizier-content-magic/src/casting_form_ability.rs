//! A form of a casting branch is a whole announced shape (rule 601.2b). A
//! form that searches as it resolves states its own object choice, so the
//! spell resolves as an ability of that form alone.
#![forbid(clippy::wildcard_enum_match_arm)]

use crate::{AbilityDefinition, AbilityZone, DefinitionCatalog, TargetPredicate, TriggerPlayer};

/// The ability that mode `ordinal` of a casting branch resolves as. `None`
/// for another ability, and for a form whose resolution needs no choice of
/// its own or owns an inspection.
#[must_use]
pub fn casting_form_ability(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
    ordinal: u32,
) -> Option<AbilityDefinition> {
    let choice = ability.mode_choice.as_ref()?;
    choice.branch.as_ref()?;
    let mode = choice.modes.iter().find(|mode| mode.ordinal == ordinal)?;
    let selection = mode.resolution_object_choice.as_ref()?;
    if crate::inspected_library_hand::decode(catalog.program(mode.program)?).is_some() {
        return None;
    }
    let mut form = ability.clone();
    form.mode_choice = None;
    form.targets.clone_from(&mode.targets);
    form.programs.resolution = Some(mode.program);
    form.resolution_object_choice = Some(selection.clone());
    Some(form)
}

/// Whether the search of a form names cards of its caster's own library.
pub(crate) fn admits_search(selection: &crate::ResolutionObjectChoiceDefinition) -> bool {
    selection.source_player == TriggerPlayer::AbilityController
        && selection.chooser == TriggerPlayer::AbilityController
        && selection.minimum <= selection.maximum
        && selection.maximum > 0
        && selection.maximum <= vizier_rules::MAXIMUM_BOUNDED_ITEMS
        && matches!(
            &selection.predicate,
            TargetPredicate::SourceControllerZoneCards {
                zone: AbilityZone::Library,
                ..
            } | TargetPredicate::SourceControllerZoneCardsWithAnySubtype {
                zone: AbilityZone::Library,
                ..
            } | TargetPredicate::SourceControllerZoneCardsWithColors {
                zone: AbilityZone::Library,
                ..
            } | TargetPredicate::SourceControllerZoneCardsWithSubtypesAndManaValue {
                zone: AbilityZone::Library,
                ..
            } | TargetPredicate::ZoneCards {
                zone: AbilityZone::Library,
                ..
            }
        )
}
