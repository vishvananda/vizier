use super::{decoder, trigger};
use crate::rules_text::token::{RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefinition, AbilityTrait, DefinitionCatalog, TriggerConditionDefinition,
    TriggerControllerScope, TriggerEventKind, TriggerSubject,
};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = trigger(ability)?;
    if trigger.event != TriggerEventKind::ZoneChange
        || trigger.to_zone != Some(crate::AbilityZone::Battlefield)
        || trigger.subject != TriggerSubject::Source
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.intervening_condition != Some(TriggerConditionDefinition::AttachedObjectIsTapped)
        || !ability.traits.contains(&AbilityTrait::UsesAttachedObject)
        || decoder(catalog, ability)?.set_object_tapped()?
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attached permanent tapped entry untap",
        ));
    }
    Ok(vec![RulesTextToken::Text(
        "When this Aura enters, if enchanted permanent is tapped, untap it.".to_owned(),
    )])
}
