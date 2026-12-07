use vizier_rules::{ActionKind, Operation, ProgramKind};

use super::fragments::{TokenBuilder, ability_activation_prefix, activation_suffix};
use super::token::{RulesTextErrorKind, RulesTextToken};
use crate::{AbilityDefinition, AbilityKind, AbilitySource, DefinitionCatalog};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("attached object activation");
    let activation = ability.activation.as_ref().ok_or_else(invalid)?;
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    if ability.kind != AbilityKind::Activated
        || !ability.targets.is_empty()
        || program.kind != ProgramKind::Resolution
        || !program.parameters.is_empty()
        || !program.captures.is_empty()
    {
        return Err(invalid());
    }
    let text = match program.operations.as_slice() {
        [
            Operation::ConstInt { out, value },
            Operation::ApplyAction {
                kind: ActionKind::PositionAttachedObjectInLibrary,
                inputs,
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ] if *out == vizier_rules::Register::new(0, vizier_rules::ValueType::Int)
            && inputs == &[*out] =>
        {
            let index = usize::try_from(*value)
                .ok()
                .and_then(|value| value.checked_sub(1))
                .ok_or_else(invalid)?;
            let ordinal = ["first", "second", "third", "fourth", "fifth"]
                .get(index)
                .ok_or_else(invalid)?;
            format!("Put enchanted creature into its owner's library {ordinal} from the top.")
        }
        [
            Operation::ApplyAction {
                kind: ActionKind::PhaseOutAttachedObjectUntilNextUntap,
                inputs,
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ] if inputs.is_empty() => "Enchanted creature phases out.".to_owned(),
        _ => return Err(invalid()),
    };
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text(text);
    output.extend(activation_suffix(catalog, face, activation));
    Ok(output.finish())
}
