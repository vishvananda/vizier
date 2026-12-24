//! Rule 107.3. The payment for X belongs to the announcement. A later
//! life gain reads the committed damage and the original target (120.4).
use super::frame::NodeBody;
use super::{Lowering, vocabulary};
use crate::{ManaKind, ManaKindSet};
use oracle_ir_grammar::model::ir;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Payment {
    pub(crate) allowed: Option<ManaKindSet>,
    pub(crate) spent_bound: Option<ManaKind>,
}

pub(crate) fn allowed(rule: &ir::CastingRule) -> Option<ManaKindSet> {
    let ir::CastingRule::RestrictMana {
        portion: ir::ManaCostPortion::X,
        filter: ir::ManaPaymentFilter::Colors(colors),
    } = rule
    else {
        return None;
    };
    let kinds = colors.iter().map(fixed).collect::<Option<Vec<_>>>()?;
    let set = ManaKindSet::from_kinds(kinds.iter().copied());
    (!set.is_empty() && set.kinds().len() == kinds.len()).then_some(set)
}

fn fixed(color: &ir::ManaColor) -> Option<ManaKind> {
    vocabulary::mana_kind(&mut Lowering::default(), color).ok()
}

fn clamped(expr: &ir::Expr, result: u32) -> bool {
    result != u32::MAX && matches!(expr, ir::Expr::ClampedDamage(id) if id.0 == result)
}

fn spent(expr: &ir::Expr) -> Option<ManaKind> {
    let ir::Expr::ManaOf {
        mana: ir::ManaOccurrence::SpentOnX,
        filter:
            ir::SpentManaFilter {
                colors: Some(colors),
                snow: false,
            },
    } = expr
    else {
        return None;
    };
    let [kind] = colors.as_slice() else {
        return None;
    };
    fixed(kind)
}

fn life(amount: &ir::Expr, result: u32) -> Option<Payment> {
    let spent_bound = if clamped(amount, result) {
        None
    } else {
        let ir::Expr::Minimum(left, right) = amount else {
            return None;
        };
        Some(if clamped(left, result) {
            spent(right)?
        } else if clamped(right, result) {
            spent(left)?
        } else {
            return None;
        })
    };
    Some(Payment {
        allowed: None,
        spent_bound,
    })
}

/// This action consumes the same legal target and damage receipt. A
/// different recipient, a second damage part, or a rider needs separate IR.
pub(crate) fn damage_result(program: &ir::Program) -> Option<Payment> {
    use ir::{Instruction::Effect, Operation, PlayerRef, PlayerSet};
    let [
        Effect {
            result,
            operation:
                Operation::DealDamage {
                    source: ir::ObjectRef::Source,
                    recipients: ir::Recipients::Targets(ir::TargetSlot(0)),
                    amount: ir::Expr::AnnouncedX,
                    preventable: true,
                    rider: None,
                    additional,
                },
        },
        Effect {
            operation:
                Operation::GainLife {
                    players: PlayerSet::One(PlayerRef::AbilityController),
                    amount,
                },
            ..
        },
    ] = program.instructions.as_slice()
    else {
        return None;
    };
    if !additional.is_empty() {
        return None;
    }
    life(amount, result.0)
}

pub(super) fn gain(target: &crate::TargetSpec, program: &ir::Program) -> Option<NodeBody> {
    if target != &crate::ability_spec::one(crate::TargetSpecPredicate::Any) {
        return None;
    }
    Some(NodeBody {
        damage_payment: Some(damage_result(program)?),
        ..NodeBody::from_program(crate::compiler_damage::damage_result_life_gain_program())
    })
}
