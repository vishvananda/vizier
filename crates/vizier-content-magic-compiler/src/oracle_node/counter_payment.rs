use super::{CounterAmount, Extent, Payment, Resolution, Scope, counter_unless_pays, ir};
/// A counter payment before an Amass instruction. The army choice of an Amass
/// is made by the engine outside the program, so a program cannot pause at it,
/// and the counter payment continuation holds it.
pub(super) fn amass_tail(
    scope: &mut Scope,
    index: usize,
    instructions: &[ir::Instruction],
    pair: &Payment<'_>,
) -> bool {
    let amass = index == 0
        && scope.extent == Extent::Whole
        && scope.resolution == Resolution::Spell
        && scope.emitter.body_is_empty()
        && matches!(
            counter_unless_pays(pair),
            Some((CounterAmount::Fixed(0..), false))
        )
        && matches!(
            instructions,
            [
                _,
                _,
                ir::Instruction::Effect {
                    operation: ir::Operation::Keyword {
                        actor: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                        action: ir::KeywordAction::Amass {
                            amount: ir::Expr::Constant(1..),
                            ..
                        },
                    },
                    ..
                },
            ]
        );
    if amass {
        scope.controller();
    }
    amass
}

/// A counter payment that ends its block also lowers in a branch and after the
/// reads that bind its amount (rule 608.2c). The frame admits the completed
/// program only when the engine can resume it.
pub(super) fn ends_block(
    index: usize,
    instructions: &[ir::Instruction],
    pair: &Payment<'_>,
) -> bool {
    index + 2 == instructions.len() && counter_unless_pays(pair).is_some()
}
