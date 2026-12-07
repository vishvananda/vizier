use vizier_rules::{ActionKind, Operation, ProgramKind, ValueType};

use super::fragments::{TokenBuilder, ability_activation_prefix, activation_suffix};
use super::token::{RulesTextErrorKind, RulesTextToken};
use crate::{AbilityDefinition, AbilityKind, AbilitySource, AbilityTrait, DefinitionCatalog};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("attached permanent destruction");
    let activation = ability.activation.as_ref().ok_or_else(invalid)?;
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    if ability.kind != AbilityKind::Activated || !ability.targets.is_empty() {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attached destruction activation axes",
        ));
    }
    if !ability.traits.contains(&AbilityTrait::UsesAttachedObject) {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attached destruction uses the attached object",
        ));
    }
    if program.kind != ProgramKind::Resolution || !program.captures.is_empty() {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attached destruction resolution program",
        ));
    }
    let [target] = program.parameters.as_slice() else {
        return Err(invalid());
    };
    let [
        Operation::ConstBool {
            out: regeneration,
            value: true,
        },
        Operation::ApplyAction {
            kind: ActionKind::DestroyObject,
            inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(invalid());
    };
    if target.value_type != ValueType::Target
        || regeneration.value_type != ValueType::Bool
        || inputs.as_slice() != [*target, *regeneration]
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attached object destruction and regeneration policy",
        ));
    }
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("Destroy enchanted land.");
    output.extend(activation_suffix(catalog, face, activation));
    Ok(output.finish())
}
