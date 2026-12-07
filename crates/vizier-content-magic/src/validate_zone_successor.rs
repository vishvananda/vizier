//! A zone-change successor is the resolution subject, optionally with its ability.
use crate::{
    AbilityDefinition, DefinitionCatalog, TriggerCapture, TriggerDefinition, TriggerEventKind,
};
use vizier_rules::ValueType;

pub(super) fn valid_capture(
    ability: &AbilityDefinition,
    catalog: &DefinitionCatalog,
    trigger: &TriggerDefinition,
) -> bool {
    trigger.captures.as_slice() == [TriggerCapture::ZoneChangeSuccessor]
        && trigger.event == TriggerEventKind::ZoneChange
        && ability
            .programs
            .resolution
            .and_then(|id| catalog.program(id))
            .is_some_and(|program| {
                let parameters = program
                    .parameters
                    .iter()
                    .map(|parameter| parameter.value_type)
                    .collect::<Vec<_>>();
                parameters == [ValueType::Object, ValueType::Player]
                    || parameters == [ValueType::Object, ValueType::Player, ValueType::Ability]
            })
}
