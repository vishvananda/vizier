//! Source-blind rendering for the bounded public two-pile procedure.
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
    let invalid = || RulesTextErrorKind::InvalidProgramShape("public library piles");
    let program = super::misc_render::resolution_program(catalog, ability)?;
    let (count, opponent_separates) =
        crate::public_library_piles::decode(program).ok_or_else(invalid)?;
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
        output.text(", reveal the top ");
    } else {
        output.text("Reveal the top ");
    }
    if count == 1 {
        output.text("card");
    } else {
        output.token(number(i64::from(count), NumberStyle::Word));
        output.text(" cards");
    }
    output.text(" of your library");
    if opponent_separates {
        output.text(". An opponent separates those cards into two piles. Put one pile into your hand and the other into your graveyard.");
    } else {
        output.text(" and separate them into two piles. An opponent chooses one of those piles. Put that pile into your hand and the other into your graveyard.");
    }
    Ok(output.finish())
}
