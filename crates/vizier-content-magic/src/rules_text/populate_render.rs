//! Source-blind decoding of the populate action and its ordered exile prefix.
use super::fragments::{TokenBuilder, ability_activation_prefix, target_phrase};
use super::token::{RulesTextErrorKind, RulesTextToken};
use crate::{AbilityDefinition, AbilityKind, AbilitySource, DefinitionCatalog};
use vizier_rules::{ActionKind, Operation, ValueType};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("typed populate action");
    let program = catalog
        .program(ability.programs.resolution.ok_or_else(invalid)?)
        .ok_or_else(invalid)?;
    let mut prefix = program.clone();
    let Some(Operation::Return) = prefix.operations.pop() else {
        return Err(invalid());
    };
    let Some(Operation::ApplyAction {
        kind: ActionKind::Populate,
        inputs,
        continuation_slot: Some(0),
        ..
    }) = prefix.operations.pop()
    else {
        return Err(invalid());
    };
    let [controller, count] = inputs.as_slice() else {
        return Err(invalid());
    };
    if controller.value_type != ValueType::Player || !program.parameters.contains(controller) {
        return Err(invalid());
    }
    let fixed = match prefix.operations.last() {
        Some(Operation::ConstInt { out, value }) if out == count && *value >= 0 => {
            let value = *value;
            prefix.operations.pop();
            Some(value)
        }
        _ if program.parameters.contains(count) && count.value_type == ValueType::Int => None,
        _ => return Err(invalid()),
    };
    let mut output = TokenBuilder::default();
    let mut lowercase = false;
    match ability.kind {
        AbilityKind::Spell => {
            if !prefix.operations.is_empty() {
                prefix.operations.push(Operation::Return);
                let [target] = ability.targets.as_slice() else {
                    return Err(invalid());
                };
                if !super::one_or_both_render::is_simple_exile(&prefix) {
                    return Err(invalid());
                }
                output.text("Exile target ");
                output.extend(target_phrase(catalog, target)?);
                output.text(", then ");
                lowercase = true;
            }
        }
        AbilityKind::Activated if prefix.operations.is_empty() => {
            output.extend(ability_activation_prefix(catalog, face, ability)?);
        }
        AbilityKind::Triggered if prefix.operations.is_empty() => {
            let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
            super::trigger_render::append_spell_cast_prefix(&mut output, catalog, trigger)?;
            output.text(", ");
            lowercase = true;
        }
        _ => return Err(invalid()),
    }
    output.text(if lowercase { "populate" } else { "Populate" });
    match fixed {
        Some(1) => {}
        Some(2) => output.text(" two times"),
        Some(value) => output.text(format!(" {value} times")),
        None => output.text(" X times"),
    }
    output.text(".");
    if catalog
        .registries
        .mechanics
        .get(ability.mechanic)
        .is_some_and(|mechanic| mechanic.external_id == "object.populate.reminder")
    {
        output.text(if fixed.is_none() { " (To populate, create a token that's a copy of a creature token you control. Do this X times.)" } else { " (Create a token that's a copy of a creature token you control.)" });
    }
    Ok(output.finish())
}
