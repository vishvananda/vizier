//! Decode a bounded tap followed by a draw from their shared typed program.

use crate::{AbilityDefinition, AbilityKind, AbilitySource, DefinitionCatalog};
use vizier_rules::{Operation, ProposalKind, ValueType};

use super::decode::ProgramDecoder;
use super::fragments::{TokenBuilder, number, target_phrase};
use super::token::{NumberStyle, RulesTextErrorKind, RulesTextToken};
use super::trigger_dynamic_render::resolution_program;

pub(super) fn render(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    render_body(catalog, ability, true)
}

pub(super) fn render_inline(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    render_body(catalog, ability, false)
}

fn render_body(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
    paragraph: bool,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = RulesTextErrorKind::InvalidProgramShape("bounded tap then controller draw");
    let [target] = ability.targets.as_slice() else {
        return Err(invalid);
    };
    let program = resolution_program(catalog, ability)?;
    let [source, controller] = program.parameters.as_slice() else {
        return Err(invalid);
    };
    let [
        tap @ ..,
        Operation::ConstInt {
            out: count,
            value: 1,
        },
        Operation::ProposeEvent {
            kind: ProposalKind::Draw,
            inputs,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(invalid);
    };
    if ability.kind != AbilityKind::Spell
        || ability.activation.is_some()
        || target.minimum != 0
        || target.maximum != 2
        || source.value_type != ValueType::Ability
        || controller.value_type != ValueType::Player
        || count.value_type != ValueType::Int
        || inputs.as_slice() != [*controller, *count]
    {
        return Err(invalid);
    }
    let mut tap_program = program.clone();
    tap_program.parameters = vec![*source];
    tap_program.operations = tap.to_vec();
    tap_program.operations.push(Operation::Return);
    if !ProgramDecoder::new(&tap_program)?.set_legal_targets_tapped()? {
        return Err(invalid);
    }
    let mut output = TokenBuilder::default();
    output.text("Tap up to ");
    output.token(number(i64::from(target.maximum), NumberStyle::Word));
    output.text(" target ");
    output.extend(target_phrase(catalog, target)?);
    output.text(if paragraph {
        "s.\nDraw a card."
    } else {
        "s. Draw a card."
    });
    Ok(output.finish())
}
