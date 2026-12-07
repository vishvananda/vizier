//! Render coordinated optional draws directly from the checked operands.
use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog};

use super::{
    fragments::{TokenBuilder, number},
    token::{NumberStyle, RulesTextErrorKind, RulesTextToken},
    trigger_render::{SimpleTriggerContext, append_simple_trigger_prefix},
};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("bounded player draws");
    let program = super::misc_render::resolution_program(catalog, ability)?;
    let terms = crate::bounded_player_draws::decode(program).ok_or_else(invalid)?;
    if !ability.targets.is_empty() {
        return Err(invalid());
    }
    let mut output = TokenBuilder::default();
    if let Some(trigger) = &ability.trigger {
        if append_simple_trigger_prefix(&mut output, catalog, face, ability, trigger)?
            != SimpleTriggerContext::SourceEnters
        {
            return Err(invalid());
        }
        output.text(", each ");
    } else {
        output.text("Each ");
    }
    if terms.other_players_only {
        output.text("other ");
    }
    output.text("player may draw up to ");
    let maximum = number(i64::from(terms.maximum), NumberStyle::Word);
    output.token(maximum.clone());
    output.text(if terms.maximum == 1 {
        " card."
    } else {
        " cards."
    });
    if terms.life_per_undrawn_card != 0 {
        output.text(" For each card less than ");
        output.token(maximum);
        output.text(" a player draws this way, that player gains ");
        output.token(number(
            i64::from(terms.life_per_undrawn_card),
            NumberStyle::Digits,
        ));
        output.text(" life.");
    }
    Ok(output.finish())
}
