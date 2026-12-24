//! Decode the canonical time travel program without consulting Oracle text.
use super::fragments::{TokenBuilder, ability_activation_prefix, number};
use super::token::NumberStyle;
use super::token::{RulesTextErrorKind, RulesTextToken};
use super::trigger_render::append_simple_trigger_prefix;
use crate::{AbilityDefinition, AbilityKind, AbilitySource, DefinitionCatalog};
use vizier_rules::{Operation, ProgramKind};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = RulesTextErrorKind::InvalidProgramShape("time travel");
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(invalid.clone())?;
    let count = u16::try_from(
        program
            .operations
            .iter()
            .filter(|op| matches!(op, Operation::Simultaneous { .. }))
            .count(),
    )
    .map_err(|_| invalid.clone())?;
    let prefix = crate::time_travel::controller_prefix(program);
    if count == 0
        || crate::time_travel::repetitions(program) != Some(count)
        || program.operations.len()
            != prefix
                + crate::time_travel::program(count, program.kind)
                    .operations
                    .len()
    {
        return Err(invalid);
    }
    let mut out = TokenBuilder::default();
    match ability.kind {
        AbilityKind::Spell if program.kind == ProgramKind::Resolution => {}
        AbilityKind::Activated if program.kind == ProgramKind::Resolution => {
            out.extend(ability_activation_prefix(catalog, face, ability)?);
        }
        AbilityKind::Triggered if program.kind == ProgramKind::TriggerResolution => {
            append_simple_trigger_prefix(
                &mut out,
                catalog,
                face,
                ability,
                ability.trigger.as_ref().ok_or(invalid.clone())?,
            )?;
            out.text(", ");
        }
        AbilityKind::Spell
        | AbilityKind::Activated
        | AbilityKind::Triggered
        | AbilityKind::Static => return Err(invalid),
    }
    out.text(if ability.kind == AbilityKind::Triggered {
        "time travel"
    } else {
        "Time travel"
    });
    if count != 1 {
        out.text(" ");
        out.token(number(i64::from(count), NumberStyle::Word));
        out.text(" times");
    }
    out.text(".");
    Ok(out.finish())
}
