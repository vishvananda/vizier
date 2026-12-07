//! Canonical rendering of the typed proliferate action.

use crate::{AbilityDefinition, AbilityKind, AbilitySource, DefinitionCatalog};
use vizier_rules::{ActionKind, Operation, ProgramKind, ProposalKind, ValueType};

use super::fragments::{TokenBuilder, ability_activation_prefix};
use super::token::{RulesTextErrorKind, RulesTextToken};
use super::trigger_render::{SimpleTriggerContext, append_simple_trigger_prefix};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    render_with_context(catalog, face, ability, false)
}

pub(super) fn render_mode(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    render_with_context(catalog, face, ability, true)
}

fn render_with_context(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    modal_instruction: bool,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = RulesTextErrorKind::InvalidProgramShape("typed proliferate action");
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(invalid.clone())?;
    let [controller, ..] = program.parameters.as_slice() else {
        return Err(invalid);
    };
    if controller.value_type != ValueType::Player
        || program.kind
            != match ability.kind {
                AbilityKind::Triggered => ProgramKind::TriggerResolution,
                AbilityKind::Spell | AbilityKind::Activated => ProgramKind::Resolution,
                AbilityKind::Static => return Err(invalid),
            }
    {
        return Err(invalid);
    }
    let (prefix, count_register) = match program.operations.as_slice() {
        [
            prefix @ ..,
            Operation::ApplyAction {
                kind: ActionKind::Proliferate,
                inputs,
                continuation_slot: Some(0),
                item_bound: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Return,
        ] if let [player, count] = inputs.as_slice()
            && player == controller =>
        {
            (prefix, *count)
        }
        _ => return Err(invalid),
    };
    let (variable, drawn) = match prefix {
        [] if program.parameters.as_slice() == [*controller, count_register] => (true, None),
        [Operation::ConstInt { out, value: 1 }, rest @ ..]
            if *out == count_register && program.parameters.as_slice() == [*controller] =>
        {
            let drawn = match rest {
                [] => None,
                [
                    Operation::ConstInt { out, value },
                    Operation::ProposeEvent {
                        kind: ProposalKind::Draw,
                        inputs,
                    },
                ] if inputs.as_slice() == [*controller, *out]
                    && *out != count_register
                    && (1..=i64::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)).contains(value) =>
                {
                    Some(*value)
                }
                _ => return Err(invalid),
            };
            (false, drawn)
        }
        _ => return Err(invalid),
    };
    let mut output = TokenBuilder::default();
    match ability.kind {
        AbilityKind::Spell => {
            if let Some(amount) = drawn {
                output.text("Draw ");
                super::zone_render::append_card_count(&mut output, amount);
                output.text(". ");
            }
        }
        AbilityKind::Activated => {
            if variable || drawn.is_some() {
                return Err(invalid);
            }
            output.extend(ability_activation_prefix(catalog, face, ability)?);
        }
        AbilityKind::Triggered => {
            if variable || drawn.is_some() {
                return Err(invalid);
            }
            if let Some(trigger) = &ability.trigger {
                if !matches!(
                    append_simple_trigger_prefix(&mut output, catalog, face, ability, trigger)?,
                    SimpleTriggerContext::SourceDies | SimpleTriggerContext::SourceDealtDamage
                ) {
                    return Err(invalid);
                }
                output.text(", proliferate.");
                return Ok(output.finish());
            }
            if !modal_instruction {
                return Err(invalid);
            }
        }
        AbilityKind::Static => return Err(invalid),
    }
    if variable {
        output.text("Proliferate X times.");
    } else {
        output.text("Proliferate.");
    }
    Ok(output.finish())
}
