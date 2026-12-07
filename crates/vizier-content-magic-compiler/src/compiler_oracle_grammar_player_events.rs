//! Fixed player effects lower independently of the ability's presentation.

use std::ops::RangeInclusive;

use oracle_ir_grammar::model::ir;

use crate::{EffectPrimitive, EffectRecipient, EffectSpec, NumberExpr};

pub(super) fn fixed_effect(
    operation: &ir::Operation,
    recipient: EffectRecipient,
) -> Option<EffectSpec> {
    use ir::{Expr::Constant, Operation, PlayerRef::AbilityController, PlayerSet};

    let (players, effect) = match operation {
        Operation::Draw {
            players,
            amount: Constant(count),
        } => (
            players,
            EffectSpec::Primitive(EffectPrimitive::Draw {
                count: NumberExpr::Constant(i64::from(super::spell_program::bounded_count(
                    *count,
                )?)),
                recipient,
            }),
        ),
        Operation::GainLife {
            players,
            amount: Constant(amount),
        } if *amount >= 0 => (
            players,
            EffectSpec::Primitive(EffectPrimitive::LifeGain {
                amount: NumberExpr::Constant(*amount),
                recipient,
            }),
        ),
        Operation::LoseLife {
            players,
            amount: Constant(amount),
        } if *amount >= 0 => (
            players,
            EffectSpec::LoseLife {
                amount: NumberExpr::Constant(*amount),
                recipient,
            },
        ),
        _ => return None,
    };
    let bound = match recipient {
        EffectRecipient::AbilityController => matches!(players, PlayerSet::One(AbilityController)),
        EffectRecipient::Target => super::spell_program::first_player(players),
        EffectRecipient::ActivePlayer => {
            matches!(players, PlayerSet::One(ir::PlayerRef::EventSubject))
        }
        _ => false,
    };
    bound.then_some(effect)
}

pub(super) fn ordered_spell(
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<super::Lowered> {
    use crate::ability_spec::{TargetSpecPredicate, one, spell_effects};

    if body.instructions.len() < 2 {
        return None;
    }
    let targeted = if super::unannounced(announcement) {
        false
    } else {
        super::spell_program::plain_player(super::single_announced_target(announcement)?)
            .then_some(())?;
        true
    };
    let effects = body
        .instructions
        .iter()
        .map(|step| {
            let ir::Instruction::Effect { operation, .. } = step else {
                return None;
            };
            resolution_effect(operation, targeted)
        })
        .collect::<Option<Vec<_>>>()?;
    if !effects
        .iter()
        .any(|effect| matches!(effect, EffectSpec::CountedObjects { .. }))
    {
        return None;
    }
    let targets = if targeted {
        vec![one(TargetSpecPredicate::Player)]
    } else {
        Vec::new()
    };
    Some((
        spell_effects(targets, effects, None),
        "spell.ordered_player_effects",
        "player_effect.ordered_counts",
    ))
}

fn resolution_effect(operation: &ir::Operation, targeted: bool) -> Option<EffectSpec> {
    fixed_effect(operation, EffectRecipient::AbilityController)
        .or_else(|| {
            targeted
                .then(|| fixed_effect(operation, EffectRecipient::Target))
                .flatten()
        })
        .or_else(|| super::object_count::draw(operation))
        .or_else(|| {
            let ir::Operation::GainLife { players, amount } = operation else {
                return None;
            };
            super::object_count::life_gain(players, amount, false).or_else(|| {
                targeted
                    .then(|| super::object_count::life_gain(players, amount, true))
                    .flatten()
            })
        })
}

pub(super) fn group_life_loss(operation: &ir::Operation) -> Option<EffectSpec> {
    use ir::{Expr, Operation, PlayerRef, PlayerSet};
    let Operation::LoseLife {
        players,
        amount: Expr::Constant(amount),
    } = operation
    else {
        return None;
    };
    if !(0..=i64::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)).contains(amount) {
        return None;
    }
    let recipient = match players {
        PlayerSet::All => EffectRecipient::AllPlayers,
        PlayerSet::OpponentsOf(PlayerRef::AbilityController) => {
            EffectRecipient::OpponentsOfAbilityController
        }
        _ => return None,
    };
    Some(EffectSpec::LoseLife {
        amount: NumberExpr::Constant(*amount),
        recipient,
    })
}

pub(super) fn draw_and_loss(
    body: &ir::Program,
    recipient: EffectRecipient,
    loss_range: RangeInclusive<i64>,
) -> Option<Vec<EffectSpec>> {
    // The renderer owns the printed draw-and-loss sentence.
    let [
        ir::Instruction::Effect {
            operation: draw, ..
        },
        ir::Instruction::Effect {
            operation: loss, ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let draw = fixed_effect(draw, recipient)?;
    let loss = fixed_effect(loss, recipient)?;
    match (&draw, &loss) {
        (
            EffectSpec::Primitive(EffectPrimitive::Draw { .. }),
            EffectSpec::LoseLife {
                amount: NumberExpr::Constant(amount),
                ..
            },
        ) if loss_range.contains(amount) => Some(vec![draw, loss]),
        _ => None,
    }
}

pub(super) fn controller_draw_and_loss(
    body: &ir::Program,
    minimum_loss: i64,
) -> Option<Vec<EffectSpec>> {
    draw_and_loss(
        body,
        EffectRecipient::AbilityController,
        minimum_loss..=i64::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS),
    )
}
