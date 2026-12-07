//! Shared interpretation of declared activated-ability programs and captures.
use crate::state::{ObjectReference, StackChoices, TypedValue};

pub(in crate::game) fn resolution_captures(
    definition: &vizier_content_magic::AbilityDefinition,
    source: &ObjectReference,
    choices: &StackChoices,
) -> Option<Vec<TypedValue>> {
    definition
        .resolution_objects
        .iter()
        .map(|tracked| {
            let object = match tracked {
                vizier_content_magic::ResolutionObjectDefinition::Source => source.clone(),
                vizier_content_magic::ResolutionObjectDefinition::TargetGroup(group) => {
                    let selected = choices
                        .target_groups
                        .iter()
                        .find(|selected| selected.restriction.0 == u32::from(*group))?;
                    let [crate::state::TargetRef::Object(object)] = selected.targets.as_slice()
                    else {
                        return None;
                    };
                    ObjectReference::Live(*object)
                }
            };
            Some(TypedValue::Object(object))
        })
        .collect()
}

pub(in crate::game) fn resolution_program(
    ability: &vizier_content_magic::AbilityDefinition,
    choices: &StackChoices,
) -> Option<vizier_content_magic::ProgramId> {
    choices
        .modes
        .first()
        .and_then(|selected| {
            ability.mode_choice.as_ref().and_then(|choice| {
                choice
                    .modes
                    .iter()
                    .find(|mode| mode.ordinal == selected.0)
                    .map(|mode| mode.program)
            })
        })
        .or(ability.programs.resolution)
}
