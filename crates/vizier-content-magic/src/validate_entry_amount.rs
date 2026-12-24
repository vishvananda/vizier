use crate::{
    AbilityDefinition, AbilityZone, DefinitionCatalog, TriggerCapture, TriggerDefinition,
    TriggerEventKind, TriggerSubject,
};
use vizier_rules::ValueType;
pub(super) fn valid_capture(
    ability: &AbilityDefinition,
    catalog: &DefinitionCatalog,
    trigger: &TriggerDefinition,
) -> bool {
    if trigger.captures != [TriggerCapture::TimesKicked]
        || trigger.event != TriggerEventKind::ZoneChange
        || trigger.subject != TriggerSubject::Source
        || trigger.to_zone != Some(AbilityZone::Battlefield)
        || trigger.intervening_condition.is_some()
    {
        return false;
    }
    let Some(program) = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
    else {
        return false;
    };
    program
        .parameters
        .iter()
        .map(|parameter| parameter.value_type)
        .eq([ValueType::Player, ValueType::Int])
}
