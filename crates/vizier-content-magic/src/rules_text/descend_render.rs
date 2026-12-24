//! Render the typed permanent-card graveyard condition and its ability word.
use super::{NumberStyle, NumberToken, RulesTextErrorKind, RulesTextToken, TermCase};
use crate::{NumberExpr, PermanentSetCondition, PermanentSetPredicate, PermanentSetQuantifier};

pub(super) fn condition(
    condition: &PermanentSetCondition,
) -> Option<Result<Vec<RulesTextToken>, RulesTextErrorKind>> {
    let (count, noun) = match condition.quantifier {
        PermanentSetQuantifier::SourceControllerGraveyardCardCountAtLeast(n) => (n, "cards"),
        PermanentSetQuantifier::SourceControllerGraveyardPermanentCardCountAtLeast(n) => {
            (n, "permanent cards")
        }
        PermanentSetQuantifier::SourceControllerGraveyardCardTypesAtLeast(n) => {
            (n, "card types among cards")
        }
        _ => return None,
    };
    if count != 0
        && matches!(
            condition.quantifier,
            PermanentSetQuantifier::SourceControllerGraveyardCardCountAtLeast(_)
        )
        && condition.predicate != PermanentSetPredicate::default()
        && condition.predicate.valid_graveyard_filter()
    {
        let mut tokens = Vec::new();
        if count == 1 {
            tokens.push(RulesTextToken::Text(if condition.negated {
                "there are no ".to_owned()
            } else {
                "there is at least one ".to_owned()
            }));
        } else {
            tokens.push(RulesTextToken::Text(if condition.negated {
                "there are fewer than ".to_owned()
            } else {
                "there are at least ".to_owned()
            }));
            tokens.push(RulesTextToken::Number(NumberToken {
                expression: NumberExpr::Constant(i64::from(count)),
                style: NumberStyle::Word,
            }));
            tokens.push(RulesTextToken::Text(" ".to_owned()));
        }
        if let [subtype] = condition.predicate.required_subtypes.as_slice() {
            tokens.push(RulesTextToken::Subtype(*subtype, TermCase::Canonical));
        } else {
            for (i, ty) in condition.predicate.card_types.iter().enumerate() {
                if i != 0 {
                    tokens.push(RulesTextToken::Text(" or ".to_owned()));
                }
                tokens.push(RulesTextToken::CardType(*ty, TermCase::Lowercase));
            }
        }
        tokens.push(RulesTextToken::Text(if count == 1 && !condition.negated {
            " card in your graveyard".to_owned()
        } else {
            " cards in your graveyard".to_owned()
        }));
        return Some(Ok(tokens));
    }
    if count == 0 || condition.predicate != PermanentSetPredicate::default() {
        return Some(Err(invalid()));
    }
    if count == 1 && condition.negated {
        return Some(Ok(vec![RulesTextToken::Text(format!(
            "there are no {noun} in your graveyard"
        ))]));
    }
    let (prefix, suffix) = if condition.negated {
        ("there are fewer than ", "")
    } else {
        ("there are ", " or more")
    };
    Some(Ok(vec![
        RulesTextToken::Text(prefix.to_owned()),
        RulesTextToken::Number(NumberToken {
            expression: NumberExpr::Constant(i64::from(count)),
            style: NumberStyle::Word,
        }),
        RulesTextToken::Text(format!("{suffix} {noun} in your graveyard")),
    ]))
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
