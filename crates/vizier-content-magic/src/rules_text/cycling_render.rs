use crate::{AbilityDefinition, AbilityKind, AbilitySource, AbilityZone, DefinitionCatalog};

use super::token::{RulesTextErrorKind, RulesTextToken};

pub(super) fn mana_symbols(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<Vec<crate::ManaSymbol>, RulesTextErrorKind> {
    let activation = ability
        .activation
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "cycling activation",
        ))?;
    if ability.kind != AbilityKind::Activated
        || ability.active_zones.zones != [AbilityZone::Hand]
        || activation.source_disposition != crate::ActivationSourceDisposition::Discard
        || activation.taps_source
        || !ability.additional_costs.is_empty()
        || !ability.targets.is_empty()
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "cycling activation shape",
        ));
    }
    let cost = catalog
        .cost(
            activation
                .mana_cost
                .ok_or(RulesTextErrorKind::InvalidProgramShape("cycling mana cost"))?,
        )
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "cycling registered cost",
        ))?;
    if cost.symbols.is_empty() {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "cycling nonempty mana cost",
        ));
    }
    Ok(cost.symbols.clone())
}

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    reminder: bool,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let symbols = mana_symbols(catalog, ability)?;
    let draw = super::numeric_render::render_draw(catalog, face, ability, false)?;
    let draw_text = draw
        .iter()
        .map(|token| token.plain_text(catalog))
        .collect::<Result<String, _>>()?;
    if !draw_text.ends_with(": Draw a card.") {
        return Err(RulesTextErrorKind::InvalidProgramShape("cycling draw"));
    }
    let mut tokens = vec![RulesTextToken::Text("Cycling ".to_owned())];
    for symbol in &symbols {
        tokens.push(RulesTextToken::ManaSymbol(symbol.clone()));
    }
    if reminder {
        tokens.push(RulesTextToken::Text(" (".to_owned()));
        for symbol in &symbols {
            tokens.push(RulesTextToken::ManaSymbol(symbol.clone()));
        }
        tokens.push(RulesTextToken::Text(", Discard this card: ".to_owned()));
        // The draw body has already been decoded from the typed program.
        tokens.push(RulesTextToken::Text("Draw a card.)".to_owned()));
    }
    Ok(tokens)
}
