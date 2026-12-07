//! Render a typed recipient life gain payment.
use super::{NumberStyle, NumberToken, RulesTextErrorKind, RulesTextToken, TokenBuilder};
use crate::{NumberExpr, TargetPredicate};

pub(super) fn append(
    output: &mut TokenBuilder,
    recipient: &TargetPredicate,
    amount: &NumberExpr,
) -> Result<(), RulesTextErrorKind> {
    if *recipient != TargetPredicate::OpponentPlayer {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "life gain cost recipient",
        ));
    }
    output.text("An opponent gains ");
    output.token(RulesTextToken::Number(NumberToken {
        expression: amount.clone(),
        style: NumberStyle::Digits,
    }));
    output.text(" life");
    Ok(())
}
