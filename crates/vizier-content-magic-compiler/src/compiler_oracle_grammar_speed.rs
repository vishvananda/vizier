//! Match player speed queries and max-speed grants using existing programs.
use oracle_ir_grammar::model::ir;

use crate::{
    AbilityZone, ActivationSourceDisposition, EffectPrimitive, EffectRecipient, EffectSpec,
    NumberExpr,
};

use super::{Lowered, conditions, single_operation, unannounced, unrestricted_activation};

pub(super) fn granted<'a>(
    condition: &ir::Condition,
    then: &'a [ir::Ability],
) -> Option<&'a ir::Ability> {
    if conditions::lower(condition)? != crate::EffectCondition::SourceControllerMaxSpeed {
        return None;
    }
    let [ability] = then else {
        return None;
    };
    matches!(
        ability,
        ir::Ability::Activated { .. } | ir::Ability::Triggered { .. }
    )
    .then_some(ability)
}

pub(super) fn graveyard(ability: &ir::Ability) -> Option<Lowered> {
    let ir::Ability::Conditional {
        condition,
        then,
        otherwise,
    } = ability
    else {
        return None;
    };
    if !otherwise.is_empty() {
        return None;
    }
    let ir::Ability::Activated {
        origin: ir::ActivationOrigin::Ordinary,
        cost,
        limits,
        announcement,
        body,
    } = granted(condition, then)?
    else {
        return None;
    };
    if !unannounced(announcement) || !unrestricted_activation(limits) {
        return None;
    }
    let [
        ir::CostPart::Mana(symbols),
        ir::CostPart::Move {
            selections,
            destination:
                ir::MovementDestination::Exile {
                    visibility: ir::ExileVisibility::FaceUp,
                    arrival,
                },
        },
    ] = cost.parts.as_slice()
    else {
        return None;
    };
    if !arrival.states.is_empty()
        || !arrival.counters.is_empty()
        || !matches!(
            selections.as_slice(),
            [ir::CostObjectSelection {
                objects: ir::ObjectSet::One(ir::ObjectRef::Source),
                choose: None
            }]
        )
        || symbols.is_empty()
    {
        return None;
    }
    let ir::Operation::Draw {
        players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
        amount: ir::Expr::Constant(count),
    } = single_operation(body)?
    else {
        return None;
    };
    let mana = super::super::casting::parsed_mana_symbols(symbols)?;
    let mut activation = crate::ability_spec::ordinary_activation(mana, false);
    activation.active_zones = Some(vec![AbilityZone::Graveyard]);
    activation.source_disposition = ActivationSourceDisposition::Exile;
    let count = super::spell_program::bounded_count(*count)?;
    crate::compiler_max_speed::grant((
        crate::ability_spec::activated_effects(
            activation,
            Vec::new(),
            vec![EffectSpec::Primitive(EffectPrimitive::Draw {
                count: NumberExpr::Constant(i64::from(count)),
                recipient: EffectRecipient::AbilityController,
            })],
            None,
        ),
        "activated.controller_draw",
        "draw.controller_numeric",
    ))
}

pub(super) fn end_step(event: &ir::EventSpec, body: &ir::Program) -> Option<Lowered> {
    use ir::{Expr, Instruction::Effect, Operation, PlayerRef::AbilityController, PlayerSet::One};
    if !matches!(
        event,
        ir::EventSpec::Turn {
            players: One(AbilityController),
            point: ir::TurnPoint::EndStepBegins
        }
    ) {
        return None;
    }
    let [
        Effect {
            operation:
                Operation::BindValue {
                    value:
                        Expr::PlayerNumber {
                            player: AbilityController,
                            number: ir::PlayerNumber::Speed,
                        },
                },
            result,
        },
        Effect {
            operation:
                Operation::Draw {
                    players: One(AbilityController),
                    amount: Expr::BoundValue(draw),
                },
            ..
        },
        Effect {
            operation:
                Operation::LoseLife {
                    players: One(AbilityController),
                    amount: Expr::BoundValue(loss),
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    (result.0 == draw.0 && result.0 == loss.0).then(crate::compiler_speed::draw_and_lose_life)
}
