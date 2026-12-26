use super::token::{RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, AbilityZone, DefinitionCatalog, TargetPredicate,
    TriggerControllerScope, TriggerEventKind, TriggerSubject, ZoneChangeReasonFilter,
};

pub(super) fn render_attached_land_return(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("attached land source return");
    let trigger = attached_zone_change_trigger(ability)?;
    if !ability
        .traits
        .contains(&crate::AbilityTrait::OptionalResolution)
    {
        return Err(invalid());
    }
    if trigger.zone_change_reason != ZoneChangeReasonFilter::Any {
        return Err(invalid());
    }
    let host = enchanted_land(catalog, trigger.object_filter.as_ref()).ok_or_else(invalid)?;
    validate_resolution_program(catalog, ability, true)?;
    Ok(vec![RulesTextToken::Text(format!(
        "When enchanted {host} is put into a graveyard, you may return this card from your graveyard to your hand."
    ))])
}

/// The printed name of the enchanted land: "land", or one basic land type.
fn enchanted_land<'catalog>(
    catalog: &'catalog DefinitionCatalog,
    filter: Option<&TargetPredicate>,
) -> Option<&'catalog str> {
    if let Some(TargetPredicate::PermanentTypes(types)) = filter {
        let land = catalog.registries.card_types.id_for("Land")?;
        return (types.as_slice() == [land]).then_some("land");
    }
    let Some(TargetPredicate::PermanentSubtypes(subtypes)) = filter else {
        return None;
    };
    let [subtype] = subtypes.as_slice() else {
        return None;
    };
    let name = catalog
        .registries
        .subtypes
        .get(*subtype)
        .map(|entry| entry.external_id.as_str())?;
    matches!(name, "Forest" | "Island" | "Mountain" | "Plains" | "Swamp").then_some(name)
}

pub(super) fn render_attached_creature_return(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("attached creature source return");
    let trigger = attached_zone_change_trigger(ability)?;
    if ability
        .traits
        .contains(&crate::AbilityTrait::OptionalResolution)
    {
        return Err(invalid());
    }
    if trigger.zone_change_reason != ZoneChangeReasonFilter::DiesOrExiled
        || trigger.object_filter
            != Some(TargetPredicate::PermanentTypes(vec![
                catalog
                    .registries
                    .card_types
                    .id_for("Creature")
                    .ok_or_else(invalid)?,
            ]))
    {
        return Err(invalid());
    }
    validate_resolution_program(catalog, ability, false)?;
    Ok(vec![RulesTextToken::Text(
        "When enchanted creature dies, return this card to its owner's hand.".to_owned(),
    )])
}

fn attached_zone_change_trigger(
    ability: &AbilityDefinition,
) -> Result<&crate::TriggerDefinition, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("attached zone-change trigger");
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    if ability.kind != AbilityKind::Triggered
        || ability.activation.is_some()
        || ability.active_zones.zones != [AbilityZone::Battlefield]
        || !ability.targets.is_empty()
        || trigger.event != TriggerEventKind::ZoneChange
        || trigger.from_zone != Some(AbilityZone::Battlefield)
        || trigger.to_zone != Some(AbilityZone::Graveyard)
        || trigger.subject != TriggerSubject::AttachedObject
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.captures != [crate::TriggerCapture::SourceZoneChangeSuccessor]
        || trigger.condition_program.is_some()
        || trigger.exclude_source
        || !trigger.additional_events.is_empty()
        || trigger.observation_condition.is_some()
        || trigger.intervening_condition.is_some()
        || trigger.step.is_some()
        || trigger.source_tap_condition != crate::SourceTapCondition::Any
        || trigger.activation_cost_filter != crate::TriggerActivationCostFilter::Any
        || trigger.activation_kind_filter != crate::TriggerActivationKindFilter::Any
        || ability.programs.condition.is_some()
        || ability.resolution_payment.is_some()
        || ability.resolution_object_choice.is_some()
    {
        return Err(invalid());
    }
    Ok(trigger)
}

fn validate_resolution_program(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
    optional: bool,
) -> Result<(), RulesTextErrorKind> {
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "attached source return resolution",
        ))?;
    if !crate::attached_source_return::is_program(program, optional) {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attached source return program kind",
        ));
    }
    Ok(())
}
