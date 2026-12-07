//! Render the typed permanent-card graveyard condition and its ability word.
use super::{NumberStyle, NumberToken, RulesTextErrorKind, RulesTextToken};
use crate::{NumberExpr, PermanentSetCondition, PermanentSetPredicate, PermanentSetQuantifier};

pub(super) fn condition(
    condition: &PermanentSetCondition,
) -> Option<Result<Vec<RulesTextToken>, RulesTextErrorKind>> {
    let PermanentSetQuantifier::SourceControllerGraveyardPermanentCardCountAtLeast(count) =
        condition.quantifier
    else {
        return None;
    };
    Some(
        if condition.negated
            || condition.predicate != PermanentSetPredicate::default()
            || count == 0
        {
            Err(invalid())
        } else {
            Ok(vec![
                RulesTextToken::Text("there are ".to_owned()),
                RulesTextToken::Number(NumberToken {
                    expression: NumberExpr::Constant(i64::from(count)),
                    style: NumberStyle::Word,
                }),
                RulesTextToken::Text(" or more permanent cards in your graveyard".to_owned()),
            ])
        },
    )
}

pub(super) fn ability_word(
    condition: Option<&PermanentSetCondition>,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let condition = condition.ok_or_else(invalid)?;
    let PermanentSetQuantifier::SourceControllerGraveyardPermanentCardCountAtLeast(count) =
        condition.quantifier
    else {
        return Err(invalid());
    };
    self::condition(condition).ok_or_else(invalid)??;
    Ok(vec![
        RulesTextToken::Text("Descend ".to_owned()),
        RulesTextToken::Number(NumberToken {
            expression: NumberExpr::Constant(i64::from(count)),
            style: NumberStyle::Digits,
        }),
        RulesTextToken::Text(" — ".to_owned()),
    ])
}

fn invalid() -> RulesTextErrorKind {
    RulesTextErrorKind::InvalidProgramShape("descend permanent-card condition")
}
