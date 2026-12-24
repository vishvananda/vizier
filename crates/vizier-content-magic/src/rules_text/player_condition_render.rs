//! Player-owned static guards without a battlefield set.
use super::{RulesTextErrorKind, RulesTextToken};
use crate::{PermanentSetCondition, PermanentSetPredicate, PermanentSetQuantifier};
fn invalid() -> RulesTextErrorKind {
    RulesTextErrorKind::InvalidProgramShape("player condition")
}
pub(super) fn render(
    condition: &PermanentSetCondition,
) -> Option<Result<Vec<RulesTextToken>, RulesTextErrorKind>> {
    if let Some(rendered) = super::celebration_render::static_condition(condition) {
        return Some(rendered);
    }
    let predicate = &condition.predicate;
    if condition.quantifier == PermanentSetQuantifier::SourceEquipped {
        return Some(if predicate == &PermanentSetPredicate::default() {
            Ok(vec![RulesTextToken::Text(if condition.negated {
                "this creature is not equipped".to_owned()
            } else {
                "this creature is equipped".to_owned()
            })])
        } else {
            Err(invalid())
        });
    }
    if let PermanentSetQuantifier::SourceControllerSpellsCastThisTurnAtLeast(qualifier, minimum) =
        condition.quantifier
    {
        use crate::SpellCastQualifier as Q;
        if predicate != &PermanentSetPredicate::default() || minimum == 0 {
            return Some(Err(invalid()));
        }
        let (article, kind) = match qualifier {
            None | Some(Q::ManaCostContainsX) => ("a", ""),
            Some(Q::Noncreature) => ("a", "noncreature "),
            Some(Q::Instant) => ("an", "instant "),
            Some(Q::InstantOrSorcery) => ("an", "instant or sorcery "),
            Some(Q::Enchantment) => ("an", "enchantment "),
            Some(Q::Multicolored) => ("a", "multicolored "),
        };
        let mut guard = match (minimum, condition.negated) {
            (1, false) => format!("you've cast {article} {kind}spell"),
            (1, true) => format!("you haven't cast {article} {kind}spell"),
            (2, false) => format!("you've cast two or more {kind}spells"),
            (_, false) => format!("you've cast {minimum} or more {kind}spells"),
            (_, true) => format!("you've cast fewer than {minimum} {kind}spells"),
        };
        if qualifier == Some(Q::ManaCostContainsX) {
            guard.push_str(if minimum == 1 {
                " with X in its mana cost"
            } else {
                " with X in their mana costs"
            });
        }
        guard.push_str(" this turn");
        return Some(Ok(vec![RulesTextToken::Text(guard)]));
    }
    if let PermanentSetQuantifier::SourceControllerCardsDrawnThisTurnAtLeast(minimum) =
        condition.quantifier
    {
        if predicate != &PermanentSetPredicate::default() || minimum == 0 {
            return Some(Err(invalid()));
        }
        let guard = match (minimum, condition.negated) {
            (1, false) => "you've drawn a card this turn".to_owned(),
            (1, true) => "you haven't drawn a card this turn".to_owned(),
            (2, false) => "you've drawn two or more cards this turn".to_owned(),
            (_, false) => format!("you've drawn {minimum} or more cards this turn"),
            (_, true) => format!("you've drawn fewer than {minimum} cards this turn"),
        };
        return Some(Ok(vec![RulesTextToken::Text(guard)]));
    }
    if let PermanentSetQuantifier::SourceControllerHandSizeAtLeast(minimum) = condition.quantifier {
        return Some(
            if predicate == &PermanentSetPredicate::default() && minimum > 0 {
                Ok(vec![RulesTextToken::Text(if condition.negated {
                    format!("you have fewer than {minimum} cards in hand")
                } else {
                    format!("you have {minimum} or more cards in hand")
                })])
            } else {
                Err(invalid())
            },
        );
    }
    if let PermanentSetQuantifier::SourceControllerLifeAtMost(threshold) = condition.quantifier {
        return Some(if predicate == &PermanentSetPredicate::default() {
            Ok(vec![RulesTextToken::Text(if condition.negated {
                format!("you have more than {threshold} life")
            } else {
                format!("you have {threshold} or less life")
            })])
        } else {
            Err(invalid())
        });
    }
    if condition.quantifier == PermanentSetQuantifier::SourceControllerHandEmpty {
        if predicate != &PermanentSetPredicate::default() {
            return Some(Err(invalid()));
        }
        return Some(Ok(vec![RulesTextToken::Text(
            if condition.negated {
                "you have cards in hand"
            } else {
                "you have no cards in hand"
            }
            .to_owned(),
        )]));
    }
    None
}
