use crate::{
    AbilityDefinition, AbilitySource, AbilityTrait, AbilityZone, DefinitionCatalog,
    TargetPredicate, TriggerControllerScope, TriggerDefinition, TriggerEventKind, TriggerSubject,
};

use super::super::fragments::{TokenBuilder, effect_recipient, object_subject};
use super::super::token::RulesTextErrorKind;

pub(super) fn append_prefix(
    output: &mut TokenBuilder,
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    trigger: &TriggerDefinition,
) -> Result<bool, RulesTextErrorKind> {
    if trigger.event != TriggerEventKind::ZoneChange
        || trigger.subject != TriggerSubject::AttachedObject
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.from_zone != Some(AbilityZone::Battlefield)
        || trigger.to_zone != Some(AbilityZone::Graveyard)
        || !ability.traits.contains(&AbilityTrait::UsesAttachedObject)
        || !matches!(
            trigger.object_filter.as_ref(),
            Some(TargetPredicate::PermanentTypes(types)) if types.len() == 1
        )
    {
        return Ok(false);
    }

    output.text("When ");
    output.extend(effect_recipient(catalog, face, ability, false)?);
    let creature = catalog.registries.card_types.id_for("Creature");
    let dies = matches!(trigger.object_filter.as_ref(), Some(TargetPredicate::PermanentTypes(types)) if creature.is_some_and(|kind| types.as_slice() == [kind]));
    output.text(if dies {
        " dies"
    } else {
        " is put into a graveyard"
    });
    Ok(true)
}

pub(in crate::rules_text) fn append_damage_prefix(
    output: &mut TokenBuilder,
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    trigger: &TriggerDefinition,
) -> Result<(), RulesTextErrorKind> {
    if trigger.event != TriggerEventKind::Damage
        || trigger.subject != TriggerSubject::SourceCombatDamage
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.object_filter != Some(TargetPredicate::Player)
        || trigger.step.is_some()
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || trigger.exclude_source
        || trigger.source_tap_condition != crate::SourceTapCondition::Any
        || !trigger.additional_events.is_empty()
        || !trigger.captures.is_empty()
        || trigger.condition_program.is_some()
        || trigger.intervening_condition.is_some()
        || trigger.observation_condition.is_some()
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "source combat damage token trigger",
        ));
    }
    output.text("Whenever ");
    output.extend(object_subject(catalog, face, false));
    output.text(" deals combat damage to a player");
    Ok(())
}
