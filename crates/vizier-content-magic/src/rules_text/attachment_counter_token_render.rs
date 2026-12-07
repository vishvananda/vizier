//! Render attachment-counted token counters from their complete typed contract.
use super::fragments::TokenBuilder;
use super::{RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefinition, AbilitySource, DefinitionCatalog, TriggerEventKind, TriggerSubject,
};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || {
        RulesTextErrorKind::InvalidProgramShape(
            "source attack and attachment-counted token counters",
        )
    };
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    crate::attachment_counter_token::parameters(program).ok_or_else(invalid)?;
    if trigger.event != TriggerEventKind::AttackersDeclared
        || trigger.subject != TriggerSubject::Source
        || !trigger.captures.is_empty()
        || !ability.targets.is_empty()
    {
        return Err(invalid());
    }
    let [token] = ability.token_definitions.as_slice() else {
        return Err(invalid());
    };
    let mut output = TokenBuilder::default();
    super::trigger_render::append_simple_trigger_prefix(
        &mut output,
        catalog,
        face,
        ability,
        trigger,
    )?;
    output.text(", ");
    if !super::misc_render::append_token_creation(
        &mut output,
        catalog,
        face,
        super::misc_render::TokenQuantity::Fixed(1),
        catalog.token(*token).ok_or_else(invalid)?,
        true,
        false,
    )? {
        return Err(invalid());
    }
    output.text(". Put a +1/+1 counter on that token for each Aura and Equipment attached to this creature other than ");
    output.token(RulesTextToken::CardName(face.name));
    output.text(".");
    Ok(output.finish())
}
