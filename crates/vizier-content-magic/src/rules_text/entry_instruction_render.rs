//! Ordinary source-entry envelopes around existing single-instruction renderers.
use super::fragments::TokenBuilder;
use super::{RulesTextErrorKind, RulesTextToken};
use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    source: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("source entry instruction");
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    let mut output = TokenBuilder::default();
    if super::trigger_render::append_simple_trigger_prefix(
        &mut output,
        catalog,
        source,
        ability,
        trigger,
    )? != super::trigger_render::SimpleTriggerContext::SourceEnters
    {
        return Err(invalid());
    }
    let mut instruction = ability.clone();
    instruction.trigger = None;
    let program = super::misc_render::resolution_program(catalog, ability)?;
    let decoder = super::decode::ProgramDecoder::new(program)?;
    let mut tokens = if let Ok(regeneration) = decoder.destroy_target() {
        super::action_render::render_destroy(catalog, source, &instruction, regeneration)?
    } else if let Ok(mut tokens) =
        super::continuous_render::render_grant_keyword(catalog, source, &instruction)
    {
        let subject = super::fragments::source_subject(catalog, source, &instruction, true);
        if !tokens.starts_with(&subject) {
            return Err(invalid());
        }
        tokens.splice(..subject.len(), [RulesTextToken::Text("It".into())]);
        tokens
    } else {
        super::controller_render::render_gain_control_while_source(catalog, source, &instruction)?
    };
    if let Some(RulesTextToken::Text(text)) = tokens.first_mut() {
        text.get_mut(..1)
            .ok_or_else(invalid)?
            .make_ascii_lowercase();
    }
    output.text(", ");
    output.extend(tokens);
    Ok(output.finish())
}
