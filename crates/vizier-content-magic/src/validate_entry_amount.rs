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
    // One integer for the count, which the entry supplies.
    let types = program
        .parameters
        .iter()
        .map(|parameter| parameter.value_type);
    types.clone().filter(|kind| *kind == ValueType::Int).count() == 1
        && types.into_iter().all(|kind| {
            matches!(
                kind,
                ValueType::Player | ValueType::Target | ValueType::Definition | ValueType::Int
            )
        })
}
