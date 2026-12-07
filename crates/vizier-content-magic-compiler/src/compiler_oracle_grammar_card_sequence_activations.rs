//! Ordered draw, discard, and scry operations on an ability controller.

use oracle_ir_grammar::model::ir::{
    ActivationLimits, Announcement, Cost, Expr::Constant, Instruction::Effect, Operation,
    PlayerRef::AbilityController, PlayerSet::One, Program,
};

use super::super::{Lowered, spell_program::bounded_count, unannounced};
use crate::ActivationSpec;

pub(in crate::compiler::oracle_grammar::lowering) fn lower(
    cost: &Cost,
    limits: &ActivationLimits,
    announcement: &Announcement,
    body: &Program,
) -> Option<Lowered> {
    if let Some(lowered) =
        super::super::role_tokens::activated_sequence(cost, limits, announcement, body)
    {
        return Some(lowered);
    }
    if let Some((draw, discard)) = draw_discard_counts(announcement, body) {
        let (activation, additional) = super::fixed_cost(cost, limits)?;
        return Some(crate::compiler_draw::draw_discard_activation(
            activation,
            additional.into_iter().collect(),
            draw,
            discard,
        ));
    }
    let (first, next) = ordered_operations(announcement, body)?;
    match (first, next) {
        (
            Operation::GainLife {
                players: One(AbilityController),
                amount: Constant(life),
            },
            Operation::Draw {
                players: One(AbilityController),
                amount: Constant(draw),
            },
        ) if *life > 0 && *draw == 1 => {
            let activation = super::fixed_activation(cost, limits)?;
            Some((
                crate::ability_spec::activated_effects(
                    activation,
                    Vec::new(),
                    vec![
                        crate::EffectSpec::Primitive(crate::EffectPrimitive::LifeGain {
                            amount: crate::NumberExpr::Constant(*life),
                            recipient: crate::EffectRecipient::AbilityController,
                        }),
                        crate::EffectSpec::Primitive(crate::EffectPrimitive::Draw {
                            count: crate::NumberExpr::Constant(*draw),
                            recipient: crate::EffectRecipient::AbilityController,
                        }),
                    ],
                    None,
                ),
                "activated.gain_life_then_draw",
                "life.gain_controller_then_draw",
            ))
        }
        (
            Operation::Discard {
                players: One(AbilityController),
                amount: Constant(discard),
                random: true,
            },
            Operation::Draw {
                players: One(AbilityController),
                amount: Constant(draw),
            },
        ) => Some(
            crate::compiler_discard::random_discard_then_draw_activation(
                super::fixed_activation(cost, limits)?,
                i64::from(bounded_count(*discard)?),
                i64::from(bounded_count(*draw)?),
            ),
        ),
        (
            Operation::Draw {
                players: One(AbilityController),
                amount: Constant(1),
            },
            Operation::Scry {
                players: One(AbilityController),
                amount: Constant(scry),
            },
        ) => {
            let (activation, additional) = super::fixed_cost(cost, limits)?;
            Some(crate::compiler_ordered_zones::draw_then_scry(
                activation,
                additional.into_iter().collect(),
                bounded_count(*scry)?,
            ))
        }
        _ => None,
    }
}

pub(in crate::compiler::oracle_grammar::lowering) fn draw_discard(
    activation: ActivationSpec,
    announcement: &Announcement,
    body: &Program,
) -> Option<Lowered> {
    let (draw, discard) = draw_discard_counts(announcement, body)?;
    Some(crate::compiler_draw::draw_discard_activation(
        activation,
        Vec::new(),
        draw,
        discard,
    ))
}

pub(in crate::compiler::oracle_grammar::lowering) fn draw_discard_counts(
    announcement: &Announcement,
    body: &Program,
) -> Option<(u16, u16)> {
    let (
        Operation::Draw {
            players: One(AbilityController),
            amount: Constant(draw),
        },
        Operation::Discard {
            players: One(AbilityController),
            amount: Constant(discard),
            random: false,
        },
    ) = ordered_operations(announcement, body)?
    else {
        return None;
    };
    Some((bounded_count(*draw)?, bounded_count(*discard)?))
}

fn ordered_operations<'a>(
    announcement: &Announcement,
    body: &'a Program,
) -> Option<(&'a Operation, &'a Operation)> {
    if !unannounced(announcement) {
        return None;
    }
    let [
        Effect {
            operation: first, ..
        },
        Effect {
            operation: next, ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    Some((first, next))
}
