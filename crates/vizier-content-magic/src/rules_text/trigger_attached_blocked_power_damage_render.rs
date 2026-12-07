use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, AbilityTrait, DefinitionCatalog,
    TargetPredicate, TriggerControllerScope, TriggerEventKind, TriggerSubject,
};

use super::super::decode::ProgramDecoder;
use super::super::fragments::{TokenBuilder, attached_subject};
use super::super::token::{RulesTextErrorKind, RulesTextToken};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "attached becomes-blocked damage trigger",
        ))?;
    let [target] = ability.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one optional creature target",
        ));
    };
    let creature = catalog.registries.card_types.id_for("Creature").ok_or(
        RulesTextErrorKind::InvalidProgramShape("creature target registry"),
    )?;
    if ability.kind != AbilityKind::Triggered
        || ability.activation.is_some()
        || ability.resolution_sacrifice.is_some()
        || target.minimum != 1
        || target.maximum != 1
        || target.predicate != TargetPredicate::PermanentTypes(vec![creature])
        || trigger.event != TriggerEventKind::BecomesBlocked
        || trigger.subject != TriggerSubject::AttachedObject
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.object_filter.is_some()
        || !trigger.additional_events.is_empty()
        || trigger.step.is_some()
        || trigger.source_tap_condition != crate::SourceTapCondition::Any
        || trigger.activation_cost_filter != crate::TriggerActivationCostFilter::Any
        || trigger.activation_kind_filter != crate::TriggerActivationKindFilter::Any
        || trigger.condition_program.is_some()
        || trigger.intervening_condition.is_some()
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || trigger.exclude_source
        || !trigger.captures.is_empty()
        || trigger.observation_condition.is_some()
        || !ability.traits.contains(&AbilityTrait::UsesAttachedObject)
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attached becomes-blocked trigger axes",
        ));
    }
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "attached power-damage resolution",
        ))?;
    let decoder = ProgramDecoder::new(program)?;
    let _ = decoder;
    if *program != crate::attached_combat_power_damage_program()
        || !ability.traits.contains(&AbilityTrait::OptionalResolution)
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attached power-damage operations",
        ));
    }

    let mut output = TokenBuilder::default();
    output.text("Whenever ");
    output.extend(attached_subject(catalog, face, false)?);
    output.text(" becomes blocked, you may have it deal damage equal to its power to target creature. If you do, the first creature assigns no combat damage this turn.");
    Ok(output.finish())
}
