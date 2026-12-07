//! Decode the keyword from the executable entry procedure.
use super::resolution_program;
use crate::rules_text::fragments::{TokenBuilder, source_subject};
use crate::rules_text::token::{NumberStyle, NumberToken, RulesTextErrorKind, RulesTextToken};
use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog};
use vizier_rules::HideawayProcedureKind;

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    reminder: bool,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let (kind, amount) = crate::decode_hideaway(resolution_program(catalog, ability)?).ok_or(
        RulesTextErrorKind::InvalidProgramShape("hideaway procedure"),
    )?;
    let mut output = TokenBuilder::default();
    match kind {
        HideawayProcedureKind::Inspect => {
            output.text("Hideaway ");
            output.token(RulesTextToken::Number(NumberToken {
                expression: crate::NumberExpr::Constant(i64::from(amount)),
                style: NumberStyle::Digits,
            }));
            if reminder {
                output.text(" (When ");
                output.extend(source_subject(catalog, face, ability, false));
                output.text(" enters, look at the top ");
                output.token(RulesTextToken::Number(NumberToken {
                    expression: crate::NumberExpr::Constant(i64::from(amount)),
                    style: NumberStyle::Word,
                }));
                output.text(" cards of your library, exile one face down, then put the rest on the bottom in a random order.)");
            }
        }
        HideawayProcedureKind::ReturnToHand => {
            output.text("When ");
            output.extend(source_subject(catalog, face, ability, false));
            output.text(" leaves the battlefield, put the exiled card into its owner's hand.");
        }
    }
    Ok(output.finish())
}
