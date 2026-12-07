use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog, TargetPredicate};

use super::fragments::TokenBuilder;
use super::token::{RulesTextErrorKind, RulesTextToken};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    render_with_pronoun(catalog, face, ability, false)
}

pub(super) fn render_they(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    render_with_pronoun(catalog, face, ability, true)
}

fn render_with_pronoun(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    neutral_pronoun: bool,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let amount = crate::land_entry_counter_choice::ability_amount(catalog, ability).ok_or(
        RulesTextErrorKind::InvalidProgramShape("land-entry counter-or-damage ability"),
    )?;
    let Some(TargetPredicate::PermanentSubtypes(subtypes)) = ability
        .trigger
        .as_ref()
        .and_then(|trigger| trigger.object_filter.as_ref())
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "land-entry subtype",
        ));
    };
    let [subtype] = subtypes.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "land-entry subtype",
        ));
    };
    let mut output = TokenBuilder::default();
    output.text("Whenever a player puts a ");
    output.token(RulesTextToken::Subtype(
        *subtype,
        super::TermCase::Canonical,
    ));
    output.text(" onto the battlefield, ");
    output.text("this enchantment");
    output.text(format!(" deals {amount} damage to that player unless "));
    output.text(if neutral_pronoun {
        "they put a "
    } else {
        "the player puts a "
    });
    output.text("-1/-1 counter on a creature they control.");
    Ok(output.finish())
}
