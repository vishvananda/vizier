//! Counter-placement quantities share the ordinary counter token vocabulary.
use super::decode::DecodedCounterChange;
use super::fragments::{TokenBuilder, counter_indefinite_article};
use super::token::{NumberStyle, NumberToken, RulesTextErrorKind, RulesTextToken};
use crate::NumberExpr;

pub(super) fn instruction(
    output: &mut TokenBuilder,
    change: &DecodedCounterChange,
) -> Result<(), RulesTextErrorKind> {
    let amount = change
        .amount
        .clone()
        .ok_or(RulesTextErrorKind::InvalidProgramShape("counter quantity"))?;
    output.text("put ");
    if amount == NumberExpr::Constant(1) {
        output.text(counter_indefinite_article(change.counter));
    } else {
        output.token(RulesTextToken::Number(NumberToken {
            expression: amount.clone(),
            style: NumberStyle::Word,
        }));
        output.text(" ");
    }
    output.token(RulesTextToken::Counter(change.counter));
    if amount != NumberExpr::Constant(1) {
        output.text("s");
    }
    Ok(())
}
