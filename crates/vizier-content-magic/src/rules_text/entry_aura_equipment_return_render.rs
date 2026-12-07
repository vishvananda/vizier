//! Renders an Aura entry trigger that returns its targeted graveyard attachments.

use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, AbilityZone, DefinitionCatalog,
    SourceTapCondition, TargetPredicate, TriggerActivationCostFilter, TriggerActivationKindFilter,
    TriggerEventKind, TriggerSubject, ZoneChangeReasonFilter,
};
use vizier_rules::MAXIMUM_BOUNDED_ITEMS;

use super::fragments::TokenBuilder;
use super::misc_render::resolution_program;
use super::token::{RulesTextErrorKind, RulesTextToken};
use super::trigger_render::{SimpleTriggerContext, append_simple_trigger_prefix};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("Aura equipment graveyard return");
    let [target] = ability.targets.as_slice() else {
        return Err(invalid());
    };
    let aura = catalog
        .registries
        .subtypes
        .id_for("Aura")
        .ok_or_else(invalid)?;
    let equipment = catalog
        .registries
        .subtypes
        .id_for("Equipment")
        .ok_or_else(invalid)?;
    let mut subtypes = vec![aura, equipment];
    subtypes.sort_unstable();
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    if ability.kind != AbilityKind::Triggered
        || ability.activation.is_some()
        || ability.active_zones.zones != [AbilityZone::Battlefield]
        || target.predicate
            != (TargetPredicate::SourceControllerZoneCardsWithAnySubtype {
                zone: AbilityZone::Graveyard,
                subtypes,
            })
        || target.minimum != 0
        || target.maximum != MAXIMUM_BOUNDED_ITEMS
        || !target.distinct
        || target.chooser != crate::TargetChooser::AbilityController
        || trigger.event != TriggerEventKind::ZoneChange
        || trigger.from_zone.is_some()
        || trigger.to_zone != Some(AbilityZone::Battlefield)
        || trigger.subject != TriggerSubject::Source
        || trigger.zone_change_reason != ZoneChangeReasonFilter::Any
        || trigger.source_tap_condition != SourceTapCondition::Any
        || trigger.controller_scope != crate::TriggerControllerScope::Any
        || trigger.exclude_source
        || trigger.observation_condition.is_some()
        || trigger.intervening_condition.is_some()
        || !trigger.additional_events.is_empty()
        || trigger.step.is_some()
        || trigger.activation_cost_filter != TriggerActivationCostFilter::Any
        || trigger.activation_kind_filter != TriggerActivationKindFilter::Any
        || ability.resolution_payment.is_some()
        || ability.resolution_sacrifice.is_some()
    {
        return Err(invalid());
    }
    let program = resolution_program(catalog, ability)?;
    if *program != crate::attachment_return_program::program() {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "Aura equipment return resolution program",
        ));
    }
    let mut output = TokenBuilder::default();
    if append_simple_trigger_prefix(&mut output, catalog, face, ability, trigger)?
        != SimpleTriggerContext::SourceEnters
    {
        return Err(invalid());
    }
    output.text(
        ", return any number of target Aura and/or Equipment cards from your graveyard to the battlefield attached to enchanted creature.",
    );
    Ok(output.finish())
}
