//! Source-blind rendering from the locked Awaken casting forms and typed action.
use super::{RulesTextBlock, RulesTextErrorKind, RulesTextRenderer, RulesTextToken};
use crate::{AbilityDefinition, DefinitionCatalog};
use vizier_rules::{ActionKind, Operation};

fn amount(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<u16, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("awaken casting program");
    let choice = ability.mode_choice.as_ref().ok_or_else(invalid)?;
    let [normal, awakened] = choice.modes.as_slice() else {
        return Err(invalid());
    };
    let printed = catalog.program(normal.program).ok_or_else(invalid)?;
    let program = catalog.program(awakened.program).ok_or_else(invalid)?;
    let suffix = program
        .operations
        .len()
        .checked_sub(4)
        .ok_or_else(invalid)?;
    let [
        Operation::ValidateTarget {
            target,
            target_spec,
        },
        Operation::ConstInt { out, value },
        Operation::ApplyAction {
            kind: ActionKind::Awaken,
            inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ] = &program.operations[suffix..]
    else {
        return Err(invalid());
    };
    if inputs.as_slice() != [*target, *out]
        || usize::try_from(*target_spec).ok() != Some(awakened.targets.len())
        || program.parameters.last() != Some(target)
        || program.parameters[..program.parameters.len() - 1] != printed.parameters
        || printed.operations.last() != Some(&Operation::Return)
        || program.operations[..suffix] != printed.operations[..printed.operations.len() - 1]
        || program.captures != printed.captures
    {
        return Err(invalid());
    }
    let amount = u16::try_from(*value).map_err(|_| invalid())?;
    if choice
        .awaken
        .as_ref()
        .is_none_or(|awaken| awaken.amount != amount)
    {
        return Err(invalid());
    }
    Ok(amount)
}

pub(super) fn block(
    renderer: &RulesTextRenderer<'_>,
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<RulesTextBlock, RulesTextErrorKind> {
    let amount = amount(catalog, ability)?;
    let awaken = ability
        .mode_choice
        .as_ref()
        .and_then(|choice| choice.awaken.as_ref())
        .ok_or(RulesTextErrorKind::InvalidProgramShape("awaken forms"))?;
    let cost = catalog
        .cost(awaken.mana_cost)
        .ok_or(RulesTextErrorKind::InvalidProgramShape("awaken cost"))?;
    let mut printed = ability.clone();
    printed.mode_choice = None;
    let mut block = renderer.render_ability(&printed)?;
    block
        .tokens
        .push(RulesTextToken::Text(format!("\nAwaken {amount}—")));
    block
        .tokens
        .extend(cost.symbols.iter().cloned().map(RulesTextToken::ManaSymbol));
    Ok(block)
}
