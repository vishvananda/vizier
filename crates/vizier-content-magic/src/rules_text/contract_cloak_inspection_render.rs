use super::super::super::fragments::TokenBuilder;
use super::super::super::token::{NumberStyle, NumberToken, RulesTextErrorKind, RulesTextToken};
use vizier_rules::{CloakProcedure, Program};

pub(super) fn render(
    program: &Program,
    reminder: bool,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let instruction = crate::cloak_program::decode(program)
        .filter(|instruction| instruction.procedure == CloakProcedure::InspectedLibraryTop)
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "cloak inspected window",
        ))?;
    let mut output = TokenBuilder::default();
    output.text("Look at the top ");
    output.token(RulesTextToken::Number(NumberToken {
        expression: crate::NumberExpr::Constant(i64::from(instruction.bound)),
        style: NumberStyle::Word,
    }));
    output.text(" cards of your library, cloak ");
    output.token(RulesTextToken::Number(NumberToken {
        expression: crate::NumberExpr::Constant(i64::from(instruction.amount)),
        style: NumberStyle::Word,
    }));
    output.text(" of them, and put the rest on the bottom of your library in a random order.");
    if reminder {
        output.text(" (To cloak a card, put it onto the battlefield face down as a 2/2 creature with ward {2}. Turn it face up any time for its mana cost if it's a creature card.)");
    }
    Ok(output.finish())
}
