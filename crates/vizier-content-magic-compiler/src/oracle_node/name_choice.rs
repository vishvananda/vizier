//! The cards whose names a printed name choice admits (CR 201.3).
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;

use crate::NameRestriction;

/// One test of a card that a name choice prints.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Test<'a> {
    Type(&'a str),
    NotType(&'a str),
    Basic,
    Nonbasic,
}

fn test(operand: &ir::Operand) -> Option<Test<'_>> {
    let ir::Operand::Term {
        family,
        form,
        operands,
    } = operand
    else {
        return None;
    };
    let [
        ir::Operand::Vocabulary {
            family: of,
            form: value,
        },
    ] = operands.as_slice()
    else {
        return None;
    };
    if family != "CardsInOracle" {
        return None;
    }
    match (form.as_str(), of.as_str()) {
        ("IsCardtype", "CardType") => Some(Test::Type(value)),
        ("IsNonCardtype", "CardType") => Some(Test::NotType(value)),
        ("IsSupertype", "SuperType") if value == "Basic" => Some(Test::Basic),
        ("IsNonSupertype", "SuperType") if value == "Basic" => Some(Test::Nonbasic),
        _ => None,
    }
}

/// The two operands of a joined form, listed or not.
fn pair<'a>(operand: &'a ir::Operand, joined: &str) -> Option<[&'a ir::Operand; 2]> {
    let ir::Operand::Term {
        family,
        form,
        operands,
    } = operand
    else {
        return None;
    };
    if family != "CardsInOracle" || form != joined {
        return None;
    }
    let parts = match operands.as_slice() {
        [ir::Operand::List(parts)] => parts.as_slice(),
        parts => parts,
    };
    match parts {
        [first, second] => Some([first, second]),
        _ => None,
    }
}

/// The restriction that the operand of a card name choice states, or nothing
/// for a restriction that the choice does not check.
pub(super) fn restriction(cards: &ir::Operand) -> Option<NameRestriction> {
    if let ir::Operand::Term {
        family,
        form,
        operands,
    } = cards
        && family == "CardsInOracle"
    {
        if form == "AnyOracleCard" && operands.is_empty() {
            return Some(NameRestriction::Any);
        }
        // "Other than a basic land card name."
        if form == "Not"
            && let [both] = operands.as_slice()
        {
            let [first, second] = pair(both, "And")?.map(test);
            return matches!(
                (first?, second?),
                (Test::Basic, Test::Type("Land")) | (Test::Type("Land"), Test::Basic)
            )
            .then_some(NameRestriction::NotBasicLand);
        }
    }
    if let Some(parts) = pair(cards, "And") {
        let [first, second] = parts.map(test);
        return match (first?, second?) {
            (Test::NotType("Creature"), Test::NotType("Land"))
            | (Test::NotType("Land"), Test::NotType("Creature")) => {
                Some(NameRestriction::NoncreatureNonland)
            }
            (Test::NotType("Artifact"), Test::NotType("Land"))
            | (Test::NotType("Land"), Test::NotType("Artifact")) => {
                Some(NameRestriction::NonartifactNonland)
            }
            (Test::Type("Land"), Test::Nonbasic) | (Test::Nonbasic, Test::Type("Land")) => {
                Some(NameRestriction::NonbasicLand)
            }
            _ => None,
        };
    }
    match test(cards)? {
        Test::NotType("Land") => Some(NameRestriction::Nonland),
        Test::Type("Creature") => Some(NameRestriction::Creature),
        Test::Type("Land") => Some(NameRestriction::Land),
        Test::Type(_) | Test::NotType(_) | Test::Basic | Test::Nonbasic => None,
    }
}
