//! A zone-change successor is the resolution subject, optionally with its ability.
use crate::{
    AbilityDefinition, DefinitionCatalog, TriggerCapture, TriggerDefinition, TriggerEventKind,
};
use vizier_rules::{CaptureKind, Operation, Program, Register, ValueType};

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
                // One captured card and one controller. A death trigger can
                // also announce targets, among them players, and create
                // tokens beside the move. The source of the ability has its
                // own mark, so it takes no captured value.
                let count = |kind| {
                    program
                        .parameters
                        .iter()
                        .filter(|parameter| {
                            parameter.value_type == kind && !marked_source(program, **parameter)
                        })
                        .count()
                };
                count(ValueType::Object) == 1
                    && (1..=1 + ability.targets.len()).contains(&count(ValueType::Player))
                    && program.parameters.iter().all(|parameter| {
                        matches!(
                            parameter.value_type,
                            ValueType::Object
                                | ValueType::Player
                                | ValueType::Ability
                                | ValueType::Definition
                        ) || (parameter.value_type == ValueType::Target
                            && !ability.targets.is_empty())
                    })
            })
}

/// Whether the program binds `parameter` to the source of its ability.
fn marked_source(program: &Program, parameter: Register) -> bool {
    program.operations.iter().any(|operation| {
        matches!(operation, Operation::Capture { capture_tag, value }
        if *value == parameter
            && *capture_tag != vizier_rules::DAMAGE_SOURCE_CAPTURE
            && program.captures.iter().any(|capture| {
                capture.tag == *capture_tag && capture.kind == CaptureKind::SourceAtCreation
            }))
    })
}
