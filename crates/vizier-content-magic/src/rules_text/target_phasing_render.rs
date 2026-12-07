//! Source-blind rendering of a targeted phase-out through the next untap.
use super::fragments::{TokenBuilder, target_phrase};
use super::token::{RulesTextErrorKind, RulesTextToken};
use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog};
use vizier_rules::{ActionKind, Operation, Register, ValueType};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = RulesTextErrorKind::InvalidProgramShape("target phase out until next untap");
    let [group] = ability.targets.as_slice() else {
        return Err(invalid);
    };
    let program = super::misc_render::resolution_program(catalog, ability)?;
    let target = Register::new(0, ValueType::Target);
    if program.parameters != [target]
        || !program.captures.is_empty()
        || !matches!(program.operations.as_slice(), [
        Operation::ValidateTarget { target: validated, target_spec: 1 },
        Operation::ApplyAction { kind: ActionKind::Phasing, inputs, continuation_slot: None, item_bound: 1 },
        Operation::Return,
    ] if *validated == target && inputs == &[target])
    {
        return Err(invalid);
    }
    let mut output = TokenBuilder::default();
    output.text("Target ");
    output.extend(target_phrase(catalog, group)?);
    output.text(" phases out.");
    Ok(output.finish())
}
