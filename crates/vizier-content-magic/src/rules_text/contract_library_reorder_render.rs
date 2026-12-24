//! Render a private fixed library inspection and chosen top order.

use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog};

use super::super::fragments::{TokenBuilder, ability_activation_prefix, activation_suffix, number};
use super::super::{NumberStyle, RulesTextErrorKind, RulesTextToken};
use super::ProgramDecoder;

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    decoder: &ProgramDecoder<'_>,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    // The text of a computed count is not part of the program.
    let Some((Some(count), targeted)) = crate::inspected_top_reorder::decode(decoder.program)
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "private inspection and top reorder",
        ));
    };
    let mut output = TokenBuilder::default();
    if let Some(trigger) = ability.trigger.as_deref() {
        if !crate::card_shape::is_source_entry_trigger(trigger) {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "source-entry library reorder",
            ));
        }
        super::super::trigger_render::append_simple_trigger_prefix(
            &mut output,
            catalog,
            face,
            ability,
            trigger,
        )?;
        output.text(", look at the top ");
    } else {
        if ability.activation.is_some() {
            output.extend(ability_activation_prefix(catalog, face, ability)?);
        }
        output.text("Look at the top ");
    }
    output.token(number(i64::from(count), NumberStyle::Word));
    let (cards, pronoun) = if count == 1 {
        (" card of ", "it")
    } else {
        (" cards of ", "them")
    };
    output.text(cards);
    output.text(if targeted { "target player's" } else { "your" });
    output.text(" library, then put ");
    output.text(pronoun);
    output.text(" back in any order.");
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}
