//! Render Behold from typed cost metadata, never from the source Oracle sentence.
use super::fragments::TokenBuilder;
use super::token::{RulesTextErrorKind, RulesTextToken, TermCase};
use crate::{AbilityDefinition, AdditionalCostDefinition, DefinitionCatalog};

pub(super) fn append_cost(
    catalog: &DefinitionCatalog,
    output: &mut TokenBuilder,
    quality: crate::BeholdQuality,
    or_pay: Option<u16>,
) -> Result<(), RulesTextErrorKind> {
    let subtype = match quality {
        crate::BeholdQuality::Subtype(subtype) => subtype,
        crate::BeholdQuality::Creature => {
            output.text("Choose a creature you control or reveal a creature card from your hand");
            return Ok(());
        }
        crate::BeholdQuality::CreatureOrWarped => {
            output.text("Choose a creature you control or a warped creature card you own in exile");
            return Ok(());
        }
    };
    let name = catalog
        .registries
        .subtypes
        .get(subtype)
        .ok_or(RulesTextErrorKind::InvalidProgramShape("behold subtype"))?;
    output.text("Behold ");
    output.text(super::fragments::indefinite_article_for_text(
        &name.external_id,
    ));
    output.token(RulesTextToken::Subtype(subtype, TermCase::Canonical));
    if let Some(amount) = or_pay {
        output.text(format!(" or pay {{{amount}}}"));
    }
    Ok(())
}

pub(super) fn append_prefix(
    catalog: &DefinitionCatalog,
    output: &mut TokenBuilder,
    ability: &AbilityDefinition,
) -> Result<bool, RulesTextErrorKind> {
    let [
        AdditionalCostDefinition::Behold {
            quality,
            or_pay: None,
            grants_flash: true,
            ..
        },
    ] = ability.additional_costs.as_slice()
    else {
        return Ok(false);
    };
    output.text("You may cast this spell as though it had flash if you ");
    let mut cost = TokenBuilder::default();
    append_cost(catalog, &mut cost, *quality, None)?;
    let mut tokens = cost.finish();
    if let Some(RulesTextToken::Text(first)) = tokens.first_mut() {
        *first = first.replacen("Behold", "behold", 1);
    }
    output.extend(tokens);
    output.text(" as an additional cost to cast it.\n");
    Ok(true)
}
