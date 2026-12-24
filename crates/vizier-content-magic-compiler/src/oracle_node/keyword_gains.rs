//! "Creatures you control gain flying until end of turn if a creature you
//! control has flying. The same is true for first strike." A resolving effect
//! decides each keyword once (rule 608.2h), so each is a test of its own
//! and a grant of its own.
use std::borrow::Cow;

use oracle_ir_grammar::model::ir;

use crate::gather::Gather as _;

/// The instructions with each gain of listed keywords written as its tests.
/// A list with a quality, as protection and landwalk are, stays as it is.
pub(super) fn written(instructions: &[ir::Instruction]) -> Cow<'_, [ir::Instruction]> {
    if !instructions.iter().any(|one| tests(one).is_some()) {
        return Cow::Borrowed(instructions);
    }
    Cow::Owned(
        instructions
            .iter()
            .flat_map(|one| tests(one).unwrap_or_else(|| vec![one.clone()]))
            .gather(),
    )
}

/// One conditional grant for each keyword, in the printed order. Each change
/// names one more set whose holders give the keyword.
fn tests(instruction: &ir::Instruction) -> Option<Vec<ir::Instruction>> {
    let ir::Instruction::Effect { result, operation } = instruction else {
        return None;
    };
    let ir::Operation::CreateContinuousEffect {
        source,
        affected,
        changes,
        duration,
        evaluation,
    } = operation
    else {
        return None;
    };
    let gains: Vec<(&ir::ObjectSet, &ir::Operand)> = changes
        .iter()
        .map(|change| {
            let ir::Change::GainAbilitiesOf {
                objects,
                kinds,
                once_each_turn: false,
                spend_as: None,
            } = change
            else {
                return None;
            };
            Some((objects, kinds.as_ref()))
        })
        .gather::<Option<_>>()?;
    let lists = gains
        .iter()
        .map(|(_, kinds)| forms(kinds))
        .gather::<Option<Vec<_>>>()?;
    let listed = lists.first()?;
    if lists.iter().any(|other| other != listed) {
        return None;
    }
    let keywords: Vec<ir::Keyword> = listed
        .iter()
        .map(|form| keywords(form))
        .gather::<Option<Vec<_>>>()?
        .into_iter()
        .flatten()
        .gather();
    keywords
        .into_iter()
        .map(|keyword| {
            let mut held = gains
                .iter()
                .map(|(objects, _)| holding(objects, &keyword).map(some))
                .gather::<Option<Vec<_>>>()?;
            let condition = if held.len() == 1 {
                held.pop()?
            } else {
                ir::Condition::AnyOf(held)
            };
            Some(ir::Instruction::If {
                condition,
                then: ir::Program {
                    instructions: vec![ir::Instruction::Effect {
                        result: result.clone(),
                        operation: ir::Operation::CreateContinuousEffect {
                            source: source.clone(),
                            affected: affected.clone(),
                            changes: vec![ir::Change::GrantKeyword(keyword)],
                            duration: duration.clone(),
                            evaluation: evaluation.clone(),
                        },
                    }],
                },
                otherwise: ir::Program {
                    instructions: Vec::new(),
                },
            })
        })
        .gather()
}

/// The set holds at least one object.
fn some(set: ir::ObjectSet) -> ir::Condition {
    ir::Condition::Compare {
        left: ir::Expr::CountObjects(Box::new(set)),
        test: ir::NumberTest::Compare {
            comparison: ir::Comparison::GreaterOrEqual,
            value: ir::Expr::Constant(1),
        },
    }
}

/// The objects of the set that have the keyword.
fn holding(set: &ir::ObjectSet, keyword: &ir::Keyword) -> Option<ir::ObjectSet> {
    if let ir::ObjectSet::Union(parts) = set {
        return parts
            .iter()
            .map(|part| holding(part, keyword))
            .gather::<Option<Vec<_>>>()
            .map(ir::ObjectSet::Union);
    }
    let ir::ObjectSet::Zone {
        scope,
        kind,
        filter,
    } = set
    else {
        return None;
    };
    Some(ir::ObjectSet::Zone {
        scope: scope.clone(),
        kind: kind.clone(),
        filter: ir::ObjectFilter::AllOf(vec![
            filter.clone(),
            ir::ObjectFilter::HasKeyword(keyword.clone()),
        ]),
    })
}

/// The listed words of a gain that are plain terms.
fn forms(kinds: &ir::Operand) -> Option<Vec<&str>> {
    crate::oracle_node::acquired::listed(kinds)
        .iter()
        .map(|kind| {
            let ir::Operand::Term {
                family,
                form,
                operands,
            } = kind
            else {
                return None;
            };
            (family == "CheckHasable" && operands.is_empty()).then_some(form.as_str())
        })
        .gather()
}

/// The keywords of one listed word. "Hexproof" is each hexproof ability
/// (rule 702.11d): an object gains the one that another object has.
fn keywords(form: &str) -> Option<Vec<ir::Keyword>> {
    if form == "AnyHexproof" {
        return Some(hexproofs());
    }
    Some(vec![match form {
        "Deathtouch" => ir::Keyword::Deathtouch,
        "DoubleStrike" => ir::Keyword::DoubleStrike,
        "Fear" => ir::Keyword::Fear,
        "FirstStrike" => ir::Keyword::FirstStrike,
        "Flying" => ir::Keyword::Flying,
        "Haste" => ir::Keyword::Haste,
        "Hexproof" => ir::Keyword::Hexproof,
        "Indestructible" => ir::Keyword::Indestructible,
        "Lifelink" => ir::Keyword::Lifelink,
        "Menace" => ir::Keyword::Menace,
        "Reach" => ir::Keyword::Reach,
        "Shroud" => ir::Keyword::Shroud,
        "Skulk" => ir::Keyword::Skulk,
        "Trample" => ir::Keyword::Trample,
        "Vigilance" => ir::Keyword::Vigilance,
        _ => return None,
    }])
}

fn hexproofs() -> Vec<ir::Keyword> {
    let colors = [
        ir::ManaColor::White,
        ir::ManaColor::Blue,
        ir::ManaColor::Black,
        ir::ManaColor::Red,
        ir::ManaColor::Green,
    ]
    .into_iter()
    .map(ir::ObjectFilter::Color);
    let monocolored = ir::ObjectFilter::Property {
        property: ir::Property::ColorCount,
        test: ir::NumberTest::Compare {
            comparison: ir::Comparison::Equal,
            value: ir::Expr::Constant(1),
        },
    };
    std::iter::once(ir::Keyword::Hexproof)
        .chain(colors.chain([monocolored]).map(|filter| {
            ir::Keyword::HexproofFrom(Box::new(ir::Protection::Objects {
                kind: ir::ObjectKind::Any,
                filter,
            }))
        }))
        .gather()
}
