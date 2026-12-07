use super::token::{RulesTextErrorKind, RulesTextToken};
use crate::{AbilityDefinition, AbilityKind, AbilitySource, DefinitionCatalog};
use vizier_rules::{ScheduleBoundaryKind, ScheduleStep};

pub(super) fn render_scheduled_effect(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    if let Some(tokens) = render_source_power_token_exile(catalog, face, ability)? {
        return Ok(tokens);
    }
    super::trigger_render::render_scheduled_trigger(catalog, face, ability)
}

fn render_source_power_token_exile(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Option<Vec<RulesTextToken>>, RulesTextErrorKind> {
    let boundary = ScheduleBoundaryKind::any(ScheduleStep::End);
    if ability.kind != AbilityKind::Activated
        || ability.trigger.is_some()
        || !ability.targets.is_empty()
        || ability.mode_choice.is_some()
        || !ability.programs.continuous.is_empty()
        || ability.token_definitions.len() != 1
    {
        return Ok(None);
    }
    let Some(program) = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
    else {
        return Ok(None);
    };
    let source_power = program == &crate::token_lifecycle_program::source_power_batch(boundary);
    let fixed = super::decode::ProgramDecoder::new(program)
        .ok()
        .and_then(|decoder| decoder.create_token_count().ok())
        .is_some_and(|count| match count {
            crate::ResolutionNumberExpression::Constant(count) => {
                crate::token_lifecycle_program::fixed_batch(count, boundary).as_ref()
                    == Some(program)
            }
            _ => false,
        });
    if !source_power && !fixed {
        return Ok(None);
    }
    let Some((linked, _)) =
        super::schedule_payload::linked_companion(catalog, ability, Some(boundary))
    else {
        return Ok(None);
    };
    if linked
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        != Some(&crate::captured_set_exile_program())
    {
        return Ok(None);
    }
    let mut tokens = super::misc_render::render_token_creation(catalog, face, ability)?;
    tokens.push(RulesTextToken::Text(
        " Exile them at the beginning of the next end step.".to_owned(),
    ));
    Ok(Some(tokens))
}
