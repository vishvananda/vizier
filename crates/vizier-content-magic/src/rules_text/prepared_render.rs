//! Decode prepared actions and the immediate entry designation from typed IR.
use super::fragments::{
    TokenBuilder, ability_activation_prefix, activation_suffix, object_subject,
};
use super::token::{RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, DefinitionCatalog, TriggerEventKind,
    TriggerSubject,
};
use vizier_rules::{ActionKind, Operation, ProgramKind, ValueType};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let id = if ability.kind == AbilityKind::Static {
        ability.programs.replacement
    } else {
        ability.programs.resolution
    };
    let program = id
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape("prepare program"))?;
    let [target] = program.parameters.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape("prepare parameter"));
    };
    let operations = if ability.targets.is_empty() {
        program.operations.as_slice()
    } else {
        let Some((
            Operation::ValidateTarget {
                target: validated,
                target_spec: 1,
            },
            operations,
        )) = program.operations.split_first()
        else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "prepare target validation",
            ));
        };
        if validated != target || ability.targets.len() != 1 {
            return Err(RulesTextErrorKind::InvalidProgramShape("prepare target"));
        }
        operations
    };
    let [
        Operation::ApplyAction {
            kind: ActionKind::PrepareObject,
            inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ] = operations
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape("prepare action"));
    };
    let expected_kind = match ability.kind {
        AbilityKind::Static => ProgramKind::Replacement,
        AbilityKind::Triggered => ProgramKind::TriggerResolution,
        _ => ProgramKind::Resolution,
    };
    if program.kind != expected_kind
        || !program.captures.is_empty()
        || target.value_type != ValueType::Target
        || inputs.as_slice() != [*target]
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "prepare action operands",
        ));
    }
    let mut output = TokenBuilder::default();
    match ability.kind {
        AbilityKind::Activated => {
            let activation =
                ability
                    .activation
                    .as_ref()
                    .ok_or(RulesTextErrorKind::InvalidProgramShape(
                        "prepare activation",
                    ))?;
            output.extend(ability_activation_prefix(catalog, face, ability)?);
            output.text(if ability.targets.is_empty() {
                "This creature becomes prepared."
            } else {
                "Target creature becomes prepared."
            });
            output.extend(activation_suffix(catalog, face, activation));
        }
        AbilityKind::Spell if ability.targets.len() == 1 => {
            output.text("Target creature becomes prepared.");
        }
        AbilityKind::Static if ability.targets.is_empty() => {
            output.extend(object_subject(catalog, face, true));
            output.text(" enters prepared.");
        }
        AbilityKind::Triggered => {
            let trigger = ability
                .trigger
                .as_ref()
                .ok_or(RulesTextErrorKind::InvalidProgramShape("prepare trigger"))?;
            if trigger.subject != TriggerSubject::Source {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "prepare trigger subject",
                ));
            }
            if trigger.event == TriggerEventKind::AttackersDeclared {
                output.text("Whenever ");
                output.extend(object_subject(catalog, face, false));
                output.text(" attacks");
            } else {
                super::trigger_render::append_simple_trigger_prefix(
                    &mut output,
                    catalog,
                    face,
                    ability,
                    trigger,
                )?;
            }
            output.text(if ability.targets.is_empty() {
                ", it becomes prepared."
            } else {
                ", target creature becomes prepared."
            });
        }
        _ => {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "prepare ability kind",
            ));
        }
    }
    Ok(output.finish())
}
