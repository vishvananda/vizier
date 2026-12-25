//! "Sacrifice an artifact with mana value X" and "Discard a card with mana
//! value X": the payer announces X and then pays with an object of that mana
//! value (rules 107.3a, 601.2b and 601.2h). The part keeps the form of its
//! owner, which holds the comparison.

use oracle_ir_grammar::model::ir;
use vizier_rules::{IntegerComparison, ObjectNumber, ObjectPredicate};

use super::context::Lowered;
use super::context::Lowering;
use super::cost;
use crate::ability_spec::SelectionPredicateSpec;
use crate::{
    AdditionalCostExtension as Extension, AdditionalCostSpec, NumberExpr, NumberVariable,
    TargetSpecPredicateInput,
};

/// The rest of `filter` beside its one comparison "mana value X".
pub(super) fn split(filter: &ir::ObjectFilter) -> Option<ir::ObjectFilter> {
    if is_value_x(filter) {
        return Some(ir::ObjectFilter::Any);
    }
    let ir::ObjectFilter::AllOf(filters) = filter else {
        return None;
    };
    let mut rest = filters.clone();
    let at = rest.iter().position(is_value_x)?;
    rest.remove(at);
    Some(match rest.as_slice() {
        [only] => only.clone(),
        [] => ir::ObjectFilter::Any,
        [_, _, ..] => ir::ObjectFilter::AllOf(rest),
    })
}

fn is_value_x(filter: &ir::ObjectFilter) -> bool {
    matches!(
        filter,
        ir::ObjectFilter::Property {
            property: ir::Property::ManaValue,
            test: ir::NumberTest::Compare {
                comparison: ir::Comparison::Equal,
                value: ir::Expr::AnnouncedX,
            },
        }
    )
}

/// One sacrificed permanent of mana value X.
pub(super) fn sacrifice(
    lowering: &mut Lowering,
    rest: &ir::ObjectFilter,
) -> Lowered<AdditionalCostSpec> {
    let reads = super::filter::Reads {
        source: true,
        names: true,
        ..super::filter::Reads::default()
    };
    let predicate = cost::object_predicate(lowering, rest, reads, "sacrifice cost predicate")?;
    Ok(AdditionalCostSpec::Extension(
        Extension::SacrificePermanentWithManaValue {
            predicate,
            mana_value: NumberExpr::Variable(NumberVariable::ChosenX),
        },
    ))
}

/// One discarded card of mana value X.
pub(super) fn discard(
    lowering: &mut Lowering,
    rest: &ir::ObjectFilter,
) -> Lowered<AdditionalCostSpec> {
    let other = (!matches!(rest, ir::ObjectFilter::Any))
        .then(|| cost::hand_card_predicate(lowering, rest))
        .transpose()?;
    let (other, mut inputs) = match other {
        Some(SelectionPredicateSpec { predicate, inputs }) => (Some(predicate), inputs),
        None => (None, Vec::new()),
    };
    let input = u16::try_from(inputs.len())
        .ok()
        .and_then(|input| input.try_into().ok())
        .expect("a predicate names few inputs");
    inputs.push(TargetSpecPredicateInput::ChosenX);
    let value = ObjectPredicate::CompareInput {
        number: ObjectNumber::ManaValue,
        comparison: IntegerComparison::Equal,
        input,
    };
    let object = SelectionPredicateSpec {
        predicate: match other {
            Some(other) => ObjectPredicate::All(vec![other, value]),
            None => value,
        },
        inputs,
    };
    Ok(AdditionalCostSpec::Extension(Extension::DiscardMatching {
        count: 1,
        object,
    }))
}

/// Whether this part takes an object of the announced mana value.
pub(super) fn reads_x(part: &AdditionalCostSpec) -> bool {
    let AdditionalCostSpec::Extension(extension) = part else {
        return false;
    };
    if let Extension::SacrificePermanentWithManaValue { mana_value, .. } = extension {
        return matches!(mana_value, NumberExpr::Variable(NumberVariable::ChosenX));
    }
    if let Extension::DiscardMatching { object, .. } = extension {
        return object.inputs.contains(&TargetSpecPredicateInput::ChosenX);
    }
    false
}
