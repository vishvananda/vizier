//! A zone-change predecessor supplies one immutable object input.
use crate::{
    AbilityDefinition, DefinitionCatalog, TriggerCapture, TriggerDefinition, TriggerEventKind,
};
use vizier_rules::ValueType;

pub(super) fn valid_capture(
    ability: &AbilityDefinition,
    catalog: &DefinitionCatalog,
    trigger: &TriggerDefinition,
) -> bool {
    trigger.captures == [TriggerCapture::ZoneChangePredecessor]
        && trigger.event == TriggerEventKind::ZoneChange
        && ability
            .programs
            .resolution
            .and_then(|id| catalog.program(id))
            .is_some_and(|program| {
                program
                    .parameters
                    .iter()
                    .filter(|parameter| parameter.value_type == ValueType::Object)
                    .count()
                    == 1
            })
}
