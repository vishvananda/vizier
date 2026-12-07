//! Optional source-entry recruitment uses the canonical search decoder.
use super::fragments::{TokenBuilder, object_subject};
use super::token::{RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, AbilityZone, DefinitionCatalog,
    SourceTapCondition, TriggerActivationCostFilter, TriggerActivationKindFilter,
    TriggerControllerScope, TriggerEventKind, TriggerSubject, ZoneChangeReasonFilter,
};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("source-entry optional search");
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    if ability.kind != AbilityKind::Triggered
        || trigger.event != TriggerEventKind::ZoneChange
        || trigger.subject != TriggerSubject::Source
        || trigger.from_zone.is_some()
        || trigger.to_zone != Some(AbilityZone::Battlefield)
        || trigger.step.is_some()
        || !trigger.additional_events.is_empty()
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.source_tap_condition != SourceTapCondition::Any
        || trigger.activation_cost_filter != TriggerActivationCostFilter::Any
        || trigger.activation_kind_filter != TriggerActivationKindFilter::Any
        || trigger.zone_change_reason != ZoneChangeReasonFilter::Any
        || trigger.object_filter.is_some()
        || trigger.exclude_source
        || trigger.observation_condition.is_some()
        || trigger.intervening_condition.is_some()
        || ability.resolution_payment.is_some()
        || ability.resolution_sacrifice.is_some()
    {
        return Err(invalid());
    }
    if !ability.targets.is_empty()
        || !ability
            .traits
            .contains(&crate::AbilityTrait::OptionalResolution)
    {
        return Err(invalid());
    }
    let choice = ability
        .resolution_object_choice
        .as_ref()
        .ok_or_else(invalid)?;
    if choice.source_player != crate::TriggerPlayer::AbilityController
        || choice.chooser != crate::TriggerPlayer::AbilityController
    {
        return Err(invalid());
    }
    let search = super::library_search_render::render_basic_land_to_hand(catalog, face, ability)?;
    let mut output = TokenBuilder::default();
    output.text("When ");
    output.extend(object_subject(catalog, face, false));
    output.text(" enters, you may search");
    let [RulesTextToken::Text(text)] = search.as_slice() else {
        return Err(invalid());
    };
    output.text(text.strip_prefix("Search").ok_or_else(invalid)?);
    Ok(output.finish())
}
