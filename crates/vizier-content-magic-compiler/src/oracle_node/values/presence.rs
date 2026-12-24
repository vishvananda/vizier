//! "The number of kinds among": how many of a fixed list of qualities at least
//! one object of a set has, such as the permanent types, the color pairs or
//! the listed keywords. Each quality is counted once however many objects have
//! it.
//!
//! Each quality is one count of the objects that match it, capped at one, and
//! the number is their sum. The owner of each operand lowers it.
//!
//! Work: one selection for each listed quality, so it is linear in the
//! candidates. The list has at most one member for each runtime keyword.

#![forbid(clippy::wildcard_enum_match_arm)]

use crate::gather::Gather as _;
use oracle_ir_grammar::model::{ir, mtg_types::CardType};

use super::super::bindings::Scope;
use super::super::context::{Lowered, Lowering, NodeCapability};
use super::lower_int;

/// The sum over `tests` of one for each test that an object of `objects`
/// passes.
fn present(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectSet,
    tests: Vec<ir::ObjectFilter>,
) -> Lowered<vizier_rules::Register> {
    let sum = tests
        .into_iter()
        .map(|filter| {
            ir::Expr::Minimum(
                Box::new(ir::Expr::CountObjects(Box::new(ir::ObjectSet::Matching {
                    objects: Box::new(objects.clone()),
                    filter,
                }))),
                Box::new(ir::Expr::Constant(1)),
            )
        })
        .reduce(|left, right| ir::Expr::Add(Box::new(left), Box::new(right)))
        .unwrap_or(ir::Expr::Constant(0));
    lower_int(lowering, scope, &sum)
}

/// Rule 110.4. Kindred is a card type and no permanent type.
pub(super) fn permanent_types(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectSet,
) -> Lowered<vizier_rules::Register> {
    let tests = [
        CardType::Artifact,
        CardType::Battle,
        CardType::Creature,
        CardType::Enchantment,
        CardType::Land,
        CardType::Planeswalker,
    ]
    .into_iter()
    .map(ir::ObjectFilter::CardType)
    .gather();
    present(lowering, scope, objects, tests)
}

/// "Different color pairs among permanents that are exactly two colors": the
/// ten pairs of rule 105.1's colors.
pub(super) fn color_pairs(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectSet,
) -> Lowered<vizier_rules::Register> {
    use ir::ManaColor as C;
    let colors = [C::White, C::Blue, C::Black, C::Red, C::Green];
    let mut tests = Vec::with_capacity(10);
    for (index, first) in colors.iter().enumerate() {
        for second in &colors[index + 1..] {
            tests.push(ir::ObjectFilter::AllOf(vec![
                ir::ObjectFilter::Color(first.clone()),
                ir::ObjectFilter::Color(second.clone()),
                ir::ObjectFilter::Property {
                    property: ir::Property::ColorCount,
                    test: ir::NumberTest::Compare {
                        comparison: ir::Comparison::Equal,
                        value: ir::Expr::Constant(2),
                    },
                },
            ]));
        }
    }
    present(lowering, scope, objects, tests)
}

/// "The number of abilities from among ... found among creatures": each listed
/// keyword, in any of its forms, counts once.
pub(super) fn abilities(
    lowering: &mut Lowering,
    scope: &mut Scope,
    expr: &ir::Expr,
    abilities: &ir::Operand,
    objects: &ir::ObjectSet,
) -> Lowered<vizier_rules::Register> {
    let ir::Operand::List(listed) = abilities else {
        return Err(lowering.refuse(
            "Expr",
            expr,
            NodeCapability::Engine("abilities that no list of keywords names"),
        ));
    };
    let mut tests = Vec::with_capacity(listed.len());
    for ability in listed {
        let ir::Operand::Term {
            family,
            form,
            operands,
        } = ability
        else {
            return Err(lowering.refuse(
                "Operand",
                ability,
                NodeCapability::Engine("abilities that no list of keywords names"),
            ));
        };
        let Some(test) = operands
            .is_empty()
            .then(|| keyword_test(family, form))
            .flatten()
        else {
            return Err(lowering.refuse(
                "Operand",
                ability,
                NodeCapability::Engine("abilities that no list of keywords names"),
            ));
        };
        tests.push(test);
    }
    present(lowering, scope, objects, tests)
}

/// The test for one leaf of the `CheckHasable` vocabulary.
fn keyword_test(family: &str, form: &str) -> Option<ir::ObjectFilter> {
    use ir::Keyword as K;
    if family != "CheckHasable" {
        return None;
    }
    let keyword = match form {
        "Deathtouch" => K::Deathtouch,
        "DoubleStrike" => K::DoubleStrike,
        "FirstStrike" => K::FirstStrike,
        "Flying" => K::Flying,
        "Haste" => K::Haste,
        "Indestructible" => K::Indestructible,
        "Lifelink" => K::Lifelink,
        "Menace" => K::Menace,
        "Reach" => K::Reach,
        "Trample" => K::Trample,
        "Vigilance" => K::Vigilance,
        // Hexproof in each form (rule 702.11e).
        "AnyHexproof" => {
            return Some(ir::ObjectFilter::HasKeywordFamily(
                ir::KeywordFamily::Hexproof,
            ));
        }
        _ => return None,
    };
    Some(ir::ObjectFilter::HasKeyword(keyword))
}
