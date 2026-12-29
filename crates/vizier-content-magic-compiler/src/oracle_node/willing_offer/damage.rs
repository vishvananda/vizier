//! Gather optional simultaneous source damage without executing it early.
use super::super::ask;
use super::{Lowered, Lowering, Operation, Register, Scope, ValueType, branch_on, ir, receipt};

pub(super) fn visit(
    lowering: &mut Lowering,
    scope: &mut Scope,
    player: Register,
    payers: u16,
) -> Lowered<()> {
    let answer = ask(scope, player);
    branch_on(
        lowering,
        scope,
        answer,
        |_, scope| {
            scope.emitter.push(Operation::Capture {
                capture_tag: payers,
                value: player,
            });
            Ok(())
        },
        |_, _| Ok(()),
    )
}

pub(super) fn emit(scope: &mut Scope, payers: u16, amount: i64) {
    let chosen = receipt::load(scope, payers, ValueType::PlayerSet);
    let recipient = scope.emitter.register(ValueType::Player);
    let amount = scope.emitter.constant(amount);
    scope
        .emitter
        .require(vizier_rules::Capability::DamageProposal);
    scope.emitter.push(Operation::Simultaneous {
        maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
        operations: vec![Operation::ForEach {
            collection: chosen,
            item: recipient,
            maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            authority: vizier_rules::IterationAuthority::FiniteCollection,
            operations: vec![Operation::ProposeEvent {
                kind: vizier_rules::ProposalKind::Damage,
                inputs: vec![recipient, amount],
            }],
        }],
    });
}

/// A simultaneous offer can gather this exact action without first executing
/// it. Other costs retain their existing timing and possibility checks.
pub(super) fn simultaneous_self_damage(cost: &ir::Cost, binding: &ir::LoopBinding) -> Option<i64> {
    let [
        ir::CostPart::PlayerAction {
            player: ir::PlayerRef::Bound(payer),
            body,
        },
    ] = cost.parts.as_slice()
    else {
        return None;
    };
    let [
        ir::Instruction::Effect {
            result,
            operation:
                ir::Operation::DealDamage {
                    source: ir::ObjectRef::Source,
                    recipients:
                        ir::Recipients::Players(ir::PlayerSet::One(ir::PlayerRef::Bound(recipient))),
                    amount: ir::Expr::Constant(amount),
                    preventable: true,
                    rider: None,
                    additional,
                },
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    (result.0 == u32::MAX
        && payer.0 == binding.0
        && recipient.0 == binding.0
        && *amount > 0
        && additional.is_empty())
    .then_some(*amount)
}

#[cfg(test)]
mod simultaneous_self_damage_tests {
    use super::*;
    use serde_json::json;

    fn cost() -> serde_json::Value {
        json!({"parts":[{"PlayerAction":{"player":{"kind":"Bound","args":0},"body":{"instructions":[
            {"kind":"Effect","args":{"result":u32::MAX,"operation":{"kind":"DealDamage","args":{
                "source":{"kind":"Source"},"amount":{"kind":"Constant","args":6},
                "recipients":{"kind":"Players","args":{"kind":"One","args":{"kind":"Bound","args":0}}},
                "preventable":true,"rider":null,"additional":[]
            }}}}
        ]}}}]})
    }

    #[test]
    fn only_bound_preventable_source_damage_is_gathered() {
        let binding: ir::LoopBinding = serde_json::from_value(json!(0)).unwrap();
        let original = cost();
        let parsed: ir::Cost = serde_json::from_value(original.clone()).unwrap();
        assert_eq!(simultaneous_self_damage(&parsed, &binding), Some(6));
        for (path, replacement) in [
            ("/parts/0/PlayerAction/player/args", json!(1)),
            (
                "/parts/0/PlayerAction/body/instructions/0/args/operation/args/recipients/args/args/args",
                json!(1),
            ),
            (
                "/parts/0/PlayerAction/body/instructions/0/args/operation/args/preventable",
                json!(false),
            ),
            (
                "/parts/0/PlayerAction/body/instructions/0/args/operation/args/amount/args",
                json!(0),
            ),
        ] {
            let mut changed = original.clone();
            *changed.pointer_mut(path).unwrap() = replacement;
            let parsed: ir::Cost = serde_json::from_value(changed).unwrap();
            assert_eq!(simultaneous_self_damage(&parsed, &binding), None, "{path}");
        }
    }
}
