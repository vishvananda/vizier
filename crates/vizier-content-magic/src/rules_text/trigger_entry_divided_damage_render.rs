use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, AbilityZone, DefinitionCatalog,
    SourceTapCondition, TargetChooser, TargetGroupDefinition, TargetPredicate,
    TriggerControllerScope, TriggerEventKind, TriggerSubject,
};

use super::super::fragments::TokenBuilder;
use super::super::token::{RulesTextErrorKind, RulesTextToken};

pub(super) fn is_divided_damage_group(target: &TargetGroupDefinition) -> bool {
    target.minimum == 0
        && target.maximum == vizier_rules::MAXIMUM_BOUNDED_ITEMS
        && target.predicate == TargetPredicate::Any
        && target.distinct
        && target.chooser == TargetChooser::AbilityController
}

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("source entry divided damage");
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    let creature = catalog
        .registries
        .card_types
        .id_for("Creature")
        .ok_or_else(invalid)?;
    if ability.kind != AbilityKind::Triggered
        || ability.activation.is_some()
        || !ability.additional_costs.is_empty()
        || ability.resolution_payment.is_some()
        || ability.resolution_sacrifice.is_some()
        || ability.resolution_object_choice.is_some()
        || !matches!(ability.targets.as_slice(), [target] if is_divided_damage_group(target))
        || trigger.event != TriggerEventKind::ZoneChange
        || !trigger.additional_events.is_empty()
        || trigger.condition_program.is_some()
        || trigger.intervening_condition.is_some()
        || trigger.observation_condition.is_some()
        || trigger.activation_cost_filter != crate::TriggerActivationCostFilter::Any
        || trigger.activation_kind_filter != crate::TriggerActivationKindFilter::Any
        || trigger.zone_change_reason != crate::ZoneChangeReasonFilter::Any
        || trigger.step.is_some()
        || trigger.from_zone.is_some()
        || trigger.to_zone != Some(AbilityZone::Battlefield)
        || trigger.object_filter != Some(TargetPredicate::PermanentTypes(vec![creature]))
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.subject != TriggerSubject::Source
        || trigger.source_tap_condition != SourceTapCondition::Any
        || trigger.exclude_source
    {
        return Err(invalid());
    }
    let damage = super::super::numeric_render::render_source_entry_chosen_division_damage(
        catalog, face, ability,
    )?;
    let mut output = TokenBuilder::default();
    output.text("When this creature enters, ");
    output.extend(damage);
    Ok(output.finish())
}
