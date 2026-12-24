//! A bound on a life difference can be evaluated atomically by the exchange
//! action. Verify that the emitted action reads the same two players.
use super::super::players;
use super::{
    ActionKind, Extent, Lowered, Lowering, NodeCapability, Operation, Register, Resolution, Scope,
    body, ir,
};

fn life_player(lowering: &mut Lowering, scope: &mut Scope, expr: &ir::Expr) -> Lowered<Register> {
    let ir::Expr::PlayerNumber {
        player,
        number: ir::PlayerNumber::Life,
    } = expr
    else {
        return Err(lowering.refuse("Expr", expr, NodeCapability::Slot("life total")));
    };
    lowering.field("player", |l| players::lower_player(l, scope, player))
}

pub(super) fn guard(
    lowering: &mut Lowering,
    scope: &mut Scope,
    condition: &ir::Condition,
    then: &ir::Program,
    otherwise: &ir::Program,
) -> Option<Lowered<()>> {
    let ir::Condition::Compare {
        left: ir::Expr::Difference(first, second),
        test:
            ir::NumberTest::Compare {
                comparison: ir::Comparison::LessOrEqual,
                value: ir::Expr::Constant(maximum),
            },
    } = condition
    else {
        return None;
    };
    Some((|| {
        let invalid = |l: &mut Lowering| {
            l.refuse(
                "Condition",
                condition,
                NodeCapability::Binding("life difference and exchange"),
            )
        };
        if scope.resolution != Resolution::Spell
            || scope.extent != Extent::Branch
            || !scope.final_step
            || !scope.emitter.body_is_empty()
            || !otherwise.instructions.is_empty()
            || *maximum < 0
            || !scope.bindings.single_player_target()
            || then.instructions.len() != 1
        {
            return Err(invalid(lowering));
        }
        let a = lowering.field("left", |l| life_player(l, scope, first))?;
        let b = lowering.field("left", |l| life_player(l, scope, second))?;
        scope.emitter.open_block();
        let result = lowering.field("then", |l| body::lower_sequence(l, scope, then));
        let mut ops = scope.emitter.close_block();
        result?;
        let [
            Operation::ConstInt { out, value },
            Operation::ApplyAction {
                kind: ActionKind::ExchangeLifeTotals,
                inputs,
                ..
            },
        ] = ops.as_mut_slice()
        else {
            return Err(invalid(lowering));
        };
        if *value != -1 || !(inputs.as_slice() == [a, b, *out] || inputs.as_slice() == [b, a, *out])
        {
            return Err(invalid(lowering));
        }
        *value = *maximum;
        for op in ops {
            scope.emitter.push(op);
        }
        Ok(())
    })())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn difference_must_compare_the_exchanged_players() {
        let target = ir::PlayerRef::Target {
            slot: ir::TargetSlot(0),
            index: 0,
        };
        let life = |player| {
            Box::new(ir::Expr::PlayerNumber {
                player,
                number: ir::PlayerNumber::Life,
            })
        };
        let compare = |first, second, limit| ir::Condition::Compare {
            left: ir::Expr::Difference(life(first), life(second)),
            test: ir::NumberTest::Compare {
                comparison: ir::Comparison::LessOrEqual,
                value: ir::Expr::Constant(limit),
            },
        };
        let branch = ir::Program {
            instructions: vec![ir::Instruction::Effect {
                result: ir::ResultId(u32::MAX),
                operation: ir::Operation::TowardPlayer {
                    action: ir::PlayerPairAction::ExchangeLife,
                    actor: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                    player: target.clone(),
                },
            }],
        };
        let empty = ir::Program {
            instructions: vec![],
        };
        let lower = |condition, otherwise| {
            let mut scope = Scope {
                resolution: Resolution::Spell,
                extent: Extent::Branch,
                final_step: true,
                ..Scope::default()
            };
            let register = scope.emitter.target(vizier_rules::ValueType::Player);
            scope.bindings.bind_target(0, 0, register, false);
            scope.emitter.begin_body();
            guard(
                &mut Lowering::default(),
                &mut scope,
                &condition,
                &branch,
                otherwise,
            )
            .unwrap()
        };
        let controller = ir::PlayerRef::AbilityController;
        assert!(lower(compare(target.clone(), controller.clone(), 0), &empty).is_ok());
        assert!(lower(compare(target.clone(), target.clone(), 5), &empty).is_err());
        assert!(lower(compare(controller.clone(), controller.clone(), 5), &empty).is_err());
        assert!(lower(compare(controller.clone(), target.clone(), -1), &empty).is_err());
        assert!(lower(compare(controller, target, 5), &branch).is_err());
    }
}
