//! Named creature tokens carry their reminder definition in their typed token record.
use super::super::fragments::{TokenBuilder, mana_cost_tokens};
use super::{AbilitySource, RulesTextErrorKind, RulesTextRenderer, RulesTextToken};
use crate::{AbilityDefinition, DefinitionCatalog, TokenDefinition};

pub(in crate::rules_text) fn has_cost(
    catalog: &DefinitionCatalog,
    token: &TokenDefinition,
) -> bool {
    catalog
        .cost(token.mana_cost)
        .is_some_and(|cost| !cost.symbols.is_empty())
}

pub(super) fn reminder(
    catalog: &DefinitionCatalog,
    source: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let Some(token) = ability
        .token_definitions
        .first()
        .and_then(|id| catalog.token(*id))
        .filter(|token| has_cost(catalog, token))
    else {
        return Ok(Vec::new());
    };
    let mut output = TokenBuilder::default();
    output.text(" (It's a ");
    output.extend(mana_cost_tokens(catalog, token.mana_cost)?);
    output.text(" ");
    for subtype in &token.type_line.subtypes {
        let name = catalog.registries.subtypes.get(*subtype).ok_or(
            RulesTextErrorKind::InvalidProgramShape("named token subtype"),
        )?;
        output.text(&name.external_id);
        output.text(" ");
    }
    output.text("creature with \"");
    let report = RulesTextRenderer::for_embedded_token(catalog, source)?.render_current(
        token.name,
        &token.abilities,
        &[],
        &[],
    );
    if let Some(error) = report.errors.into_iter().next() {
        return Err(error.kind);
    }
    for (index, block) in report.blocks.into_iter().enumerate() {
        if index != 0 {
            output.text(" and ");
        }
        output.extend(block.tokens.into_iter().map(|token| match token {
            RulesTextToken::CardName(name) => RulesTextToken::LiteralCardName(name),
            other => other,
        }));
    }
    output.text("\")");
    Ok(output.finish())
}
