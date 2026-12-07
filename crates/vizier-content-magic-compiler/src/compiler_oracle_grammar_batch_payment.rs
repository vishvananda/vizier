//! Lower a single optional payment per player with one shared consequence.

use oracle_ir_grammar::model::ir;

use crate::{
    EffectSpec, PermanentType, SourceTapCondition, TriggerControllerScope, TriggerStep,
    TriggerSubject, ability_spec,
};

use super::super::{Lowered, is_source_entry, payment, single_operation};

use ir::{
    Expr::Constant,
    Instruction,
    ObjectRef::Source,
    ObjectSet, Operation,
    PlayerRef::{AbilityController, Bound},
    PlayerSet::{self, One},
};

pub(super) fn lower(event: &ir::EventSpec, body: &ir::Program) -> Option<Lowered> {
    let [
        Instruction::Effect {
            result,
            operation:
                Operation::BatchOptionalPayments {
                    players,
                    opportunities: Constant(1),
                    binding,
                    cost,
                    declined: None,
                },
        },
        Instruction::If {
            condition: ir::Condition::PaymentChosen(payment),
            then,
            otherwise,
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if result.0 != payment.0 || !otherwise.instructions.is_empty() {
        return None;
    }
    let follow_up = single_operation(then)?;
    match (event, players, follow_up) {
        (
            ir::EventSpec::Turn {
                point: ir::TurnPoint::UpkeepBegins,
                players: PlayerSet::All,
            },
            PlayerSet::All,
            Operation::Destroy {
                objects: ObjectSet::One(Source),
                regeneration: true,
            },
        ) => {
            let [ir::CostPart::Choice(options)] = cost.parts.as_slice() else {
                return None;
            };
            let [sacrifice, take_damage] = options.as_slice() else {
                return None;
            };
            let (count, objects) = payment::selected_sacrifice(sacrifice)?;
            let permanent_type = payment::battlefield_type(objects)?;
            let damage = damage_payment(take_damage, binding)?;
            let mut trigger = ability_spec::step_trigger_spec(
                TriggerStep::Upkeep,
                TriggerControllerScope::Any,
                SourceTapCondition::Any,
            );
            trigger.subject = TriggerSubject::Source;
            let mechanic = if permanent_type == PermanentType::Land {
                "trigger.any_player_sacrifice_lands_or_damage"
            } else {
                "trigger.any_player_sacrifice_permanents_or_damage"
            };
            Some((
                ability_spec::trigger_ast(
                    trigger,
                    vec![EffectSpec::BatchOptionalSacrificeOrDamage {
                        permanent_type,
                        count,
                        damage,
                        opponents_only: false,
                        sacrifice_source: false,
                    }],
                ),
                "trigger.each_upkeep_any_player_sacrifice_or_damage",
                mechanic,
            ))
        }
        (
            event,
            PlayerSet::OpponentsOf(AbilityController),
            Operation::Sacrifice {
                players: One(AbilityController),
                objects: ObjectSet::One(Source),
                choose: None,
            },
        ) if is_source_entry(event) => Some((
            crate::compiler_triggers::source_entry_trigger_ast(
                None,
                None,
                vec![EffectSpec::BatchOptionalSacrificeOrDamage {
                    permanent_type: PermanentType::Creature,
                    count: 0,
                    damage: damage_payment(cost, binding)?,
                    opponents_only: true,
                    sacrifice_source: true,
                }],
            ),
            "trigger.entry_any_opponent_optional_damage",
            "trigger.batch_optional_opponent_damage",
        )),
        _ => None,
    }
}

fn damage_payment(cost: &ir::Cost, binding: &ir::LoopBinding) -> Option<i64> {
    let [
        ir::CostPart::PlayerAction {
            player: Bound(payer),
            body,
        },
    ] = cost.parts.as_slice()
    else {
        return None;
    };
    let Operation::DealDamage {
        source: Source,
        amount: Constant(damage),
        recipients: ir::Recipients::Players(One(Bound(recipient))),
        preventable: true,
        rider: None,
        additional,
    } = single_operation(body)?
    else {
        return None;
    };
    (payer.0 == binding.0 && recipient.0 == binding.0 && *damage > 0 && additional.is_empty())
        .then_some(*damage)
}
