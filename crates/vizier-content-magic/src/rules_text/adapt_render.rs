//! Render the keyword only after validating its complete typed program.
use super::fragments::{TokenBuilder, ability_activation_prefix, activation_suffix};
use super::token::{NumberStyle, NumberToken, RulesTextErrorKind, RulesTextToken};
use crate::{AbilityDefinition, AbilityKind, AbilitySource, DefinitionCatalog, NumberExpr};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("adapt conditional counter action");
    if ability.kind != AbilityKind::Activated || !ability.targets.is_empty() {
        return Err(invalid());
    }
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    let converts = crate::convert_adapt_program::decode(program);
    let amount = converts
        .or_else(|| crate::adapt_program::decode(program))
        .ok_or_else(invalid)?;
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    if converts.is_some() {
        output.text("Convert ");
        output.extend(super::fragments::source_subject(
            catalog, face, ability, false,
        ));
        output.text(", then adapt ");
    } else {
        output.text("Adapt ");
    }
    output.token(RulesTextToken::Number(NumberToken {
        expression: NumberExpr::Constant(amount),
        style: NumberStyle::Digits,
    }));
    output.text(".");
    let mechanic = catalog
        .registries
        .mechanics
        .get(ability.mechanic)
        .ok_or_else(invalid)?;
    if mechanic.external_id.ends_with(".reminder") {
        output.text(" (If this creature has no +1/+1 counters on it, put ");
        if amount == 1 {
            output.text("a");
        } else {
            output.token(RulesTextToken::Number(NumberToken {
                expression: NumberExpr::Constant(amount),
                style: NumberStyle::Word,
            }));
        }
        output.text(if amount == 1 {
            " +1/+1 counter"
        } else {
            " +1/+1 counters"
        });
        output.text(" on it.)");
    }
    output.extend(activation_suffix(
        catalog,
        face,
        ability.activation.as_ref().ok_or_else(invalid)?,
    ));
    Ok(output.finish())
}
