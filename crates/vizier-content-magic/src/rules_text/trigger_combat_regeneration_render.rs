use vizier_rules::{DurationKind, ValueType};

use crate::{
    AbilityDefinition, DefinitionCatalog, TargetPredicate, TriggerControllerScope, TriggerEventKind,
};

use super::super::token::{RulesTextErrorKind, RulesTextToken};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = super::trigger(ability)?;
    let creature = catalog.registries.card_types.id_for("Creature").ok_or(
        RulesTextErrorKind::MissingSemanticToken(super::super::SemanticTokenKind::CardType),
    )?;
    if trigger.event != TriggerEventKind::CombatBlock
        || trigger.subject != crate::TriggerSubject::Any
        || trigger.object_filter != Some(TargetPredicate::PermanentTypes(vec![creature]))
        || trigger.step.is_some()
        || trigger.source_tap_condition != crate::SourceTapCondition::Any
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.condition_program.is_some()
        || trigger.intervening_condition.is_some()
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || trigger.exclude_source
        || !trigger.captures.is_empty()
        || !ability.targets.is_empty()
        || ability.activation.is_some()
        || ability.resolution_payment.is_some()
        || ability.resolution_sacrifice.is_some()
        || ability.resolution_object_choice.is_some()
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "combat regeneration prohibition trigger",
        ));
    }
    let [continuous_id] = ability.programs.continuous.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one combat regeneration prohibition contribution",
        ));
    };
    if !matches!(
        crate::decode_static_operation(catalog.program(*continuous_id).ok_or(
            RulesTextErrorKind::InvalidProgramShape("combat regeneration prohibition contribution",)
        )?),
        Ok(crate::StaticOperation::CantBeRegenerated { target_capture: 0 })
    ) {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "combat regeneration prohibition contribution",
        ));
    }
    let resolution = super::decoder(catalog, ability)?;
    resolution.require_continuous_effect(&DurationKind::UntilEndOfTurn)?;
    resolution.require_capture(0, ValueType::Target)?;
    let [subject, ability_parameter] = resolution.program.parameters.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "combat regeneration prohibition parameters",
        ));
    };
    if subject.value_type != ValueType::Object || ability_parameter.value_type != ValueType::Ability
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "combat regeneration prohibition parameter types",
        ));
    }
    Ok(vec![RulesTextToken::Text(
        "Whenever this creature blocks or becomes blocked by a creature, that creature can't be regenerated this turn.".to_owned(),
    )])
}
