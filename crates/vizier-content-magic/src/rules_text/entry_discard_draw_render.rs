//! Render the self-entry envelope around the canonical optional discard program.
use super::fragments::TokenBuilder;
use super::token::{NumberStyle, NumberToken, RulesTextErrorKind, RulesTextToken};
use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = RulesTextErrorKind::InvalidProgramShape("self entry optional discard and draw");
    let trigger = ability.trigger.as_ref().ok_or(invalid.clone())?;
    let count = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .and_then(crate::optional_discard_followup::decode)
        .ok_or(invalid.clone())?;
    if !ability.targets.is_empty() || ability.activation.is_some() {
        return Err(invalid);
    }
    let mut output = TokenBuilder::default();
    if !matches!(
        super::trigger_render::append_simple_trigger_prefix(
            &mut output,
            catalog,
            face,
            ability,
            trigger
        )?,
        super::trigger_render::SimpleTriggerContext::SourceEnters
    ) {
        return Err(invalid);
    }
    output.text(", you may discard a card. If you do, draw ");
    if count == 1 {
        output.text("a card.");
    } else {
        output.token(RulesTextToken::Number(NumberToken {
            expression: crate::NumberExpr::Constant(i64::from(count)),
            style: NumberStyle::Word,
        }));
        output.text(" cards.");
    }
    Ok(output.finish())
}
