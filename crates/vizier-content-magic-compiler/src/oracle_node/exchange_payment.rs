//! "Exchange control of this creature and up to one target creature. If you
//! don't or can't make an exchange, sacrifice this creature." And "exchange
//! control of this creature and target creature. If you do, ...". The exchange is
//! a part of a mandatory payment, and it is made only as a whole (rules
//! 118.3 and 701.12b).
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{ActionKind, Capability, Operation, QueryKind, SelectorKind, ValueType};

use super::bindings::Scope;
use super::context::{Lowered, Lowering};
use super::flow::Payment;
use super::flow::accepted_payment::{branch_on, consequence, outcomes};
use super::operation::apply;

/// The exchanged target slot of a payment that is only an exchange of the
/// source with an "up to one" target.
fn exchanged_slot(pair: &Payment<'_>) -> Option<u16> {
    let [ir::CostPart::PlayerAction { body, .. }] = pair.cost.parts.as_slice() else {
        return None;
    };
    let [ir::Instruction::Effect { operation, .. }] = body.instructions.as_slice() else {
        return None;
    };
    let ir::Operation::Keyword {
        action:
            ir::KeywordAction::ExchangeControl {
                first: ir::ObjectRef::Source,
                second: ir::ObjectRef::Target { slot, index: 0 },
            },
        actor: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
    } = operation
    else {
        return None;
    };
    (!pair.optional && matches!(pair.player, ir::PlayerRef::AbilityController)).then_some(slot.0)
}

/// Lower the exchange and the two consequences. `None` is another payment.
/// An illegal target leaves the pair with one member, so nothing is
/// exchanged and the payment is not made.
pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    pair: &Payment<'_>,
) -> Option<Lowered<()>> {
    let slot = exchanged_slot(pair)?;
    let both = if let Some(group) = scope
        .bindings
        .group(slot)
        .filter(|group| group.permanent && group.maximum == 1)
    {
        let targets = group.objects;
        let source = scope.source_object()?;
        let own = scope.emitter.register(ValueType::ObjectSet);
        scope.emitter.require(Capability::CandidateSelection);
        scope.emitter.push(Operation::Select {
            out: own,
            selector: SelectorKind::ObjectsFromPair,
            inputs: vec![source, source],
            maximum: 1,
        });
        let both = scope.emitter.register(ValueType::ObjectSet);
        scope.emitter.push(Operation::Select {
            out: both,
            selector: SelectorKind::ObjectSetUnion,
            inputs: vec![own, targets],
            maximum: 2,
        });
        both
    } else {
        // One announced permanent, which the exchange needs.
        super::game_action::exchanged_pair(
            scope,
            &ir::ObjectRef::Source,
            &ir::ObjectRef::Target {
                slot: ir::TargetSlot(slot),
                index: 0,
            },
        )?
    };
    let possible = scope.emitter.register(ValueType::Bool);
    scope.emitter.require(Capability::StateQuery);
    scope.emitter.push(Operation::Query {
        out: possible,
        kind: QueryKind::ControlExchangePossible,
        inputs: vec![both],
    });
    apply(scope, ActionKind::ExchangeControl, vec![both], 2);
    let (then, otherwise) = outcomes(pair);
    Some(branch_on(
        lowering,
        scope,
        possible,
        |lowering, scope| consequence(lowering, scope, "then", then),
        |lowering, scope| consequence(lowering, scope, "otherwise", otherwise),
    ))
}
