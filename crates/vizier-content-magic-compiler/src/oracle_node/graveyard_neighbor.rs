//! "If this card is in your graveyard with a creature card directly above
//! it" (rules 404.2 and 603.4): the one card nearer the top is read at both
//! checks of the condition.
#![forbid(clippy::wildcard_enum_match_arm)]

use super::{
    context::{Lowered, Lowering, NodeCapability},
    objects,
};
use crate::PermanentType;
use oracle_ir_grammar::model::{ir, mtg_types::CardType};
use vizier_rules::{Capability, IntegerComparison, Operation, QueryKind, Register, ValueType};

pub(super) fn directly_above(
    lowering: &mut Lowering,
    scope: &mut super::bindings::Scope,
    condition: &ir::Condition,
    card: &ir::ObjectRef,
    player: &ir::PlayerRef,
    above: &ir::ObjectFilter,
) -> Lowered<Register> {
    if !matches!(card, ir::ObjectRef::Source)
        || !matches!(player, ir::PlayerRef::AbilityController)
        || !matches!(above, ir::ObjectFilter::CardType(CardType::Creature))
    {
        return Err(lowering.refuse(
            "Condition",
            condition,
            NodeCapability::Engine("a read of the card directly above for these operands"),
        ));
    }
    let Some(source) = scope.source_object() else {
        return Err(lowering.refuse(
            "Condition",
            condition,
            NodeCapability::Engine("the source as an object in this frame"),
        ));
    };
    let source = objects::as_target(scope, source);
    let mask = scope
        .emitter
        .constant(i64::from(PermanentType::Creature.runtime_bit()));
    let count = scope.emitter.register(ValueType::Int);
    scope.emitter.require(Capability::StateQuery);
    scope.emitter.push(Operation::Query {
        out: count,
        kind: QueryKind::ObjectDirectlyAboveSourceByCardTypeCount,
        inputs: vec![source, mask],
    });
    let one = scope.emitter.constant(1);
    let out = scope.emitter.register(ValueType::Bool);
    scope.emitter.push(Operation::CompareInt {
        out,
        left: count,
        right: one,
        comparison: IntegerComparison::GreaterThanOrEqual,
    });
    Ok(out)
}
