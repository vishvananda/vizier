use super::trigger;
use crate::rules_text::token::{RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefinition, AbilitySource, DefinitionCatalog, PermanentType, TargetPredicate,
    TriggerControllerScope, TriggerEventKind, TriggerSubject, ZoneChangeReasonFilter,
};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid =
        || RulesTextErrorKind::InvalidProgramShape("attached land death owner-hand return");
    let trigger = trigger(ability)?;
    let Some(TargetPredicate::PermanentTypes(types)) = &trigger.object_filter else {
        return Err(invalid());
    };
    let land = catalog
        .registries
        .card_types
        .id_for(PermanentType::Land.oracle_name())
        .ok_or_else(invalid)?;
    if trigger.event != TriggerEventKind::ZoneChange
        || trigger.from_zone != Some(crate::AbilityZone::Battlefield)
        || trigger.to_zone != Some(crate::AbilityZone::Graveyard)
        || trigger.zone_change_reason != ZoneChangeReasonFilter::DiesOrExiled
        || trigger.subject != TriggerSubject::AttachedObject
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.exclude_source
        || trigger.intervening_condition.is_some()
        || types != &[land]
    {
        return Err(invalid());
    }
    if trigger.captures != [crate::TriggerCapture::ZoneChangeSuccessor] {
        return Err(invalid());
    }
    crate::rules_text::trigger_owner_hand_render::validate_program(catalog, ability)?;
    Ok(vec![RulesTextToken::Text(
        "When enchanted land dies, return that card to its owner's hand.".to_owned(),
    )])
}
