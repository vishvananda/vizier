//! Render ordinary typed entry effects, including opponent loss followed by controller gain.
use super::fragments::TokenBuilder;
use super::{RulesTextErrorKind, RulesTextToken};
use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog};
use vizier_rules::{Operation, ProposalKind};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    source: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("source entry effect");
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    let mut prefix = TokenBuilder::default();
    let context = super::trigger_render::append_simple_trigger_prefix(
        &mut prefix,
        catalog,
        source,
        ability,
        trigger,
    )?;
    if context != super::trigger_render::SimpleTriggerContext::SourceEnters {
        return Err(invalid());
    }
    if let Ok(tokens) =
        super::trigger_render::render_source_life_change_trigger(catalog, source, ability)
    {
        return Ok(tokens);
    }
    if let Ok(tokens) = super::trigger_render::render_simple_trigger(catalog, source, ability) {
        return Ok(tokens);
    }
    let program = super::misc_render::resolution_program(catalog, ability)?;
    if let [controller] = program.parameters.as_slice()
        && let [
            loss_ops @ ..,
            Operation::ConstInt {
                out: gain,
                value: amount,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::LifeChange,
                inputs,
            },
            Operation::Return,
        ] = program.operations.as_slice()
        && inputs.as_slice() == [*controller, *gain]
        && *amount >= 0
    {
        let mut loss_program = program.clone();
        loss_program.operations = loss_ops.to_vec();
        loss_program.operations.push(Operation::Return);
        let loss = super::opponents_life_loss_render::decode_loss(&loss_program)?
            .checked_neg()
            .ok_or_else(invalid)?;
        prefix.text(format!(
            ", each opponent loses {loss} life and you gain {amount} life."
        ));
        return Ok(prefix.finish());
    }
    if !ability.programs.continuous.is_empty() {
        let mut instruction = ability.clone();
        instruction.trigger = None;
        if let Ok(mut tokens) = super::action_render::render_pump(catalog, source, &instruction)
            && let Some(RulesTextToken::Text(first)) = tokens.first_mut()
            && let Some(initial) = first.get_mut(..1)
        {
            initial.make_ascii_lowercase();
            prefix.text(", ");
            prefix.extend(tokens);
            return Ok(prefix.finish());
        }
        return super::entry_instruction_render::render(catalog, source, ability);
    }
    if let Ok(tokens) = super::entry_instruction_render::render(catalog, source, ability) {
        return Ok(tokens);
    }
    let mut tokens = super::one_or_both_render::render_single_exile(catalog, source, ability)?;
    if let Some(RulesTextToken::Text(text)) = tokens.first_mut() {
        text.get_mut(..1)
            .ok_or_else(invalid)?
            .make_ascii_lowercase();
    }
    prefix.text(", ");
    prefix.extend(tokens);
    Ok(prefix.finish())
}
