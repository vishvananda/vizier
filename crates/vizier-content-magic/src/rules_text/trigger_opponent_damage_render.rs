use super::super::fragments::TokenBuilder;
use super::super::token::{RulesTextErrorKind, RulesTextToken};
use super::number;
use crate::{
    AbilityDefinition, AbilitySource, AbilityZone, DefinitionCatalog, NumberExpr, TargetPredicate,
    TriggerControllerScope, TriggerEventKind, TriggerObservationCondition, TriggerSubject,
};

pub(crate) fn render(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("target-opponent trigger damage");
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    let [target] = ability.targets.as_slice() else {
        return Err(invalid());
    };
    if target.predicate != TargetPredicate::OpponentPlayer
        || target.minimum != 1
        || target.maximum != 1
        || !target.distinct
        || trigger.condition_program.is_some()
        || trigger.intervening_condition.is_some()
        || trigger.subject != TriggerSubject::Any
    {
        return Err(invalid());
    }
    let mut output = TokenBuilder::default();
    let prefix = if trigger.event == TriggerEventKind::ZoneChange
        && trigger.from_zone.is_none()
        && trigger.to_zone == Some(AbilityZone::Battlefield)
        && trigger.controller_scope == TriggerControllerScope::SourceController
        && trigger.exclude_source
        && trigger.observation_condition.is_none()
        && trigger.object_filter
            == Some(TargetPredicate::PermanentTypes(vec![
                catalog
                    .registries
                    .card_types
                    .id_for("Creature")
                    .ok_or_else(invalid)?,
            ])) {
        "Whenever another creature you control enters, "
    } else if trigger.event == TriggerEventKind::ZoneChange
        && trigger.from_zone.is_none()
        && trigger.to_zone == Some(AbilityZone::Battlefield)
        && trigger.controller_scope == TriggerControllerScope::SourceController
        && trigger.exclude_source
        && trigger.observation_condition.is_none()
        && trigger.object_filter
            == Some(TargetPredicate::PermanentTypesOrSubtypes {
                card_types: vec![
                    catalog
                        .registries
                        .card_types
                        .id_for("Artifact")
                        .ok_or_else(invalid)?,
                ],
                subtypes: vec![
                    catalog
                        .registries
                        .subtypes
                        .id_for("Villain")
                        .ok_or_else(invalid)?,
                ],
            })
    {
        "Whenever another Villain and/or artifact you control enters, "
    } else if trigger.event == TriggerEventKind::SpellCast
        && trigger.from_zone.is_none()
        && trigger.to_zone.is_none()
        && trigger.controller_scope == TriggerControllerScope::Any
        && !trigger.exclude_source
        && trigger.object_filter.is_none()
        && trigger.observation_condition == Some(TriggerObservationCondition::SpellCastOrdinal(2))
    {
        "Whenever a player casts their second spell each turn, "
    } else if trigger.event == TriggerEventKind::SpellCast
        && matches!(
            trigger.observation_condition,
            Some(
                TriggerObservationCondition::SpellCastOrdinal(0)
                    | TriggerObservationCondition::QualifiedSpellCastOrdinal { ordinal: 0, .. }
            )
        )
    {
        super::append_spell_cast_prefix(&mut output, catalog, trigger)?;
        ", "
    } else {
        return Err(invalid());
    };
    let amount = super::super::numeric_render::decode_targeted_damage(catalog, ability)?;
    let NumberExpr::Constant(value) = amount else {
        return Err(invalid());
    };
    if value <= 0 {
        return Err(invalid());
    }
    output.text(prefix);
    output.text("this creature deals ");
    output.token(number(NumberExpr::Constant(value)));
    output.text(" damage to target opponent.");
    Ok(output.finish())
}
