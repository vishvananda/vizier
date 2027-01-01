//! The mana part of a cost paid during a resolution (CR 118.12).
//!
//! The part is one `PayCost` instruction. The engine asks the payer in the
//! ordinary payment decision, so that the payer can activate mana abilities
//! (CR 605.3a) and can decline. A computed amount is read before the
//! instruction, when the payment is made (CR 601.2f, 608.2h).
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{
    Capability, MAXIMUM_BOUNDED_ITEMS, ManaCostColor, ManaCostOperand, ManaCostSymbol, Operation,
    Register, ValueType,
};

use crate::oracle_node::bindings::Scope;
use crate::oracle_node::context::{Lowered, Lowering, NodeCapability};
use crate::oracle_node::flow::payment_forms;
use crate::oracle_node::{object_refs, objects, paid, values};

/// The printed symbols of a mana cost, and the generic mana that a number
/// adds to them.
pub(in crate::oracle_node) struct ManaPart<'a> {
    pub(super) symbols: Vec<ManaCostSymbol>,
    x: Option<X<'a>>,
    /// The generic mana that the part asks once for each unit of a number.
    each: Option<(i64, &'a ir::Expr)>,
    /// The object whose mana cost is paid, and the generic mana taken off it.
    of: Option<(&'a ir::ObjectRef, u32)>,
}

enum X<'a> {
    /// The value announced for this spell or ability (CR 107.3a).
    Announced,
    /// The value that the ability defines (CR 107.3c).
    Defined(&'a ir::Expr),
}

/// Read a mana cost. `defined` gives the `{X}` that the ability defines.
///
/// The result is `None` for a symbol that the payment cannot ask for, and for
/// an `{X}` that the payer would choose while paying.
pub(super) fn read<'a>(
    scope: &Scope,
    mana: &[ir::ManaSymbol],
    defined: Option<&'a ir::Expr>,
) -> Option<ManaPart<'a>> {
    if mana.is_empty() || mana.len() > usize::from(MAXIMUM_BOUNDED_ITEMS) {
        return None;
    }
    let mut symbols = Vec::new();
    let mut variables = 0_usize;
    for symbol in mana {
        match symbol {
            ir::ManaSymbol::Generic(0) => {}
            ir::ManaSymbol::Generic(amount) => symbols.push(ManaCostSymbol::Generic(*amount)),
            ir::ManaSymbol::Color(color) => {
                symbols.push(if matches!(color, ir::ManaColor::Colorless) {
                    ManaCostSymbol::Colorless
                } else {
                    ManaCostSymbol::Colored(colored(color)?)
                });
            }
            ir::ManaSymbol::Hybrid(first, second) => {
                let (first, second) = (colored(first)?, colored(second)?);
                if first == second {
                    return None;
                }
                symbols.push(ManaCostSymbol::Hybrid(first, second));
            }
            ir::ManaSymbol::Snow => symbols.push(ManaCostSymbol::Snow),
            ir::ManaSymbol::X => variables += 1,
            ir::ManaSymbol::Phyrexian(_)
            | ir::ManaSymbol::MonocoloredHybrid(_)
            | ir::ManaSymbol::Rainbow => return None,
        }
    }
    let x = match (variables, defined) {
        (0, None) if !symbols.is_empty() => None,
        (1, Some(value)) => Some(X::Defined(value)),
        (1, None) if scope.variable_x => Some(X::Announced),
        _ => return None,
    };
    Some(ManaPart {
        symbols,
        x,
        each: None,
        of: None,
    })
}

/// Read "{N} for each ...". Only generic mana repeats: the payment adds one
/// computed number to the printed symbols, so a repeated colored symbol has
/// no reading.
pub(super) fn repeated<'a>(part: &ir::CostPart, times: &'a ir::Expr) -> Option<ManaPart<'a>> {
    let ir::CostPart::Mana(mana) = part else {
        return None;
    };
    let mut generic = 0_i64;
    for symbol in mana {
        let ir::ManaSymbol::Generic(amount) = symbol else {
            return None;
        };
        generic += i64::from(*amount);
    }
    (generic > 0).then_some(ManaPart {
        symbols: Vec::new(),
        x: None,
        each: Some((generic, times)),
        of: None,
    })
}

/// The mana cost of an object, less some generic mana.
pub(super) const fn of_object(object: &ir::ObjectRef, less: u32) -> ManaPart<'_> {
    ManaPart {
        symbols: Vec::new(),
        x: None,
        each: None,
        of: Some((object, less)),
    }
}

const fn colored(color: &ir::ManaColor) -> Option<ManaCostColor> {
    match color {
        ir::ManaColor::White => Some(ManaCostColor::White),
        ir::ManaColor::Blue => Some(ManaCostColor::Blue),
        ir::ManaColor::Black => Some(ManaCostColor::Black),
        ir::ManaColor::Red => Some(ManaCostColor::Red),
        ir::ManaColor::Green => Some(ManaCostColor::Green),
        ir::ManaColor::Colorless | ir::ManaColor::Chosen => None,
    }
}

/// Ask `player` to pay, and return the register that says whether they paid.
pub(in crate::oracle_node) fn pay(
    lowering: &mut Lowering,
    scope: &mut Scope,
    player: Register,
    part: &ManaPart<'_>,
    mandatory: bool,
) -> Lowered<Register> {
    let generic = match (&part.x, part.each) {
        (None, None) => None,
        (None, Some((generic, times))) => Some(lowering.field("cost", |lowering| {
            payment_forms::scaled(lowering, scope, generic, times)
        })?),
        (Some(X::Announced), _) => scope.announced_x(),
        (Some(X::Defined(value)), _) => Some(lowering.field("cost", |lowering| {
            values::nonnegative(lowering, scope, value)
        })?),
    };
    let of = match part.of {
        Some((object, less)) => {
            // The source is read as an object, and as it last existed if it
            // has left (rule 608.2h). A paid move records its arrivals.
            let register = lowering.field("cost", |lowering| {
                if objects::is_source(scope, object) {
                    object_refs::known(lowering, scope, object)
                } else if let ir::ObjectRef::Query { objects, .. } = object
                    && paid::entered(scope, objects)
                    && let Some(arrivals) = paid::one(scope, object)
                {
                    // The move's receipt identifies the new permanent (CR 400.7).
                    // Read its cost after entry, before asking the payer.
                    Ok(object_refs::sole(scope, arrivals))
                } else {
                    object_refs::lower_object(lowering, scope, object)
                }
            })?;
            if register.value_type != ValueType::Object {
                return Err(lowering.refuse(
                    "ObjectRef",
                    object,
                    NodeCapability::Engine("mana cost of a target"),
                ));
            }
            Some((register, less))
        }
        None => None,
    };
    let paid = scope.emitter.register(ValueType::Bool);
    scope.emitter.require(Capability::CostPayment);
    scope.emitter.push(Operation::PayCost {
        out: paid,
        cost: ManaCostOperand {
            symbols: part.symbols.clone(),
            generic,
            mandatory,
            of: of.map(|(register, _)| register),
            less: of.map_or(0, |(_, less)| less),
            any: false,
            repeated: false,
        },
        payer: player,
    });
    Ok(paid)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ir::CostObjectView::{Inputs, Performed};
    use ir::ObjectPhase::{After, Before};

    #[test]
    fn reduced_cost_reads_only_the_performed_singleton_arrival() {
        let mut scope = Scope::default();
        let player = scope.emitter.parameter(ValueType::Player);
        let before = scope.emitter.parameter(ValueType::ObjectSet);
        let after = scope.emitter.parameter(ValueType::ObjectSet);
        let side = |set| {
            Ok(paid::Side {
                set,
                facts: paid::Facts::LastKnown,
            })
        };
        scope.paid.insert(
            (7, 1),
            paid::Paid {
                before: side(before),
                after: side(after),
                one: true,
                exiled: false,
                entered: true,
            },
        );
        let query = |receipt, part, view, phase, index| ir::ObjectRef::Query {
            objects: Box::new(ir::ObjectSet::CostObjects {
                payment: ir::PaymentRef::Resolution(ir::ResultId(receipt)),
                component: vec![part],
                view,
                phase,
            }),
            index,
        };
        let object = query(7, 1, Performed, After, 0);
        let result = pay(
            &mut Lowering::default(),
            &mut scope,
            player,
            &of_object(&object, 3),
            false,
        )
        .unwrap();
        assert!(matches!(
            scope.emitter.current_block(),
            [
                Operation::Query { kind: vizier_rules::QueryKind::SoleObject, inputs, out },
                Operation::PayCost { out: answer, cost, payer },
            ] if inputs.as_slice() == [after] && cost.of == Some(*out)
                && cost.less == 3 && !cost.mandatory && *payer == player && *answer == result
        ));
        for invalid in [
            query(6, 1, Performed, After, 0),
            query(7, 2, Performed, After, 0),
            query(7, 1, Inputs, After, 0),
            query(7, 1, Performed, Before, 0),
            query(7, 1, Performed, After, 1),
        ] {
            assert!(
                pay(
                    &mut Lowering::default(),
                    &mut scope,
                    player,
                    &of_object(&invalid, 3),
                    false,
                )
                .is_err()
            );
        }
        scope.paid.get_mut(&(7, 1)).unwrap().one = false;
        assert!(
            pay(
                &mut Lowering::default(),
                &mut scope,
                player,
                &of_object(&object, 3),
                false,
            )
            .is_err()
        );
    }
}
