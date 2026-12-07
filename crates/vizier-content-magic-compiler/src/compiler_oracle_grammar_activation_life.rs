//! Life changes that depend on an activation's target, payment, or chosen X.

use oracle_ir_grammar::model::ir;

use crate::ability_spec::activated_effects;
use crate::{
    ActivationSourceDisposition, AdditionalCostSpec, EffectPrimitive, EffectRecipient, EffectSpec,
    NumberExpr, NumberVariable, PermanentType, TargetSpecPredicate,
};

use super::{Lowered, activation, permanents, player_events, spell_program, unannounced};

pub(super) fn lower(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    use ir::{Instruction::Effect, Operation, PlayerRef::AbilityController, PlayerSet};

    if let Some((predicate, amount)) = spell_program::fixed_targeted_drain(announcement, body) {
        let (activation, additional) = activation::fixed_cost(cost, limits)?;
        return Some(crate::compiler_player_life_loss::activated(
            activation,
            additional.into_iter().collect(),
            predicate,
            NumberExpr::Constant(amount),
            true,
        ));
    }
    if unannounced(announcement)
        && let Some(effects) = player_events::controller_draw_and_loss(body, 0)
    {
        let (activation, additional) = activation::fixed_cost(cost, limits)?;
        return Some(crate::compiler_fixed_draw_life::activated(
            activation,
            additional.into_iter().collect(),
            effects,
        ));
    }
    match body.instructions.as_slice() {
        [
            Effect {
                operation:
                    Operation::GainLife {
                        players: PlayerSet::One(AbilityController),
                        amount,
                    },
                ..
            },
        ] if unannounced(announcement) => controller_life_gain(cost, limits, amount),
        _ => None,
    }
}

fn controller_life_gain(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    amount: &ir::Expr,
) -> Option<Lowered> {
    use ir::{
        CostObjectView, Expr, Information, ObjectPhase, ObjectRef, ObjectSet, PaymentRef, Property,
        Recipients,
    };
    match amount {
        Expr::AnnouncedX => Some((
            activated_effects(
                activation::chosen_x_activation(cost, limits)?,
                Vec::new(),
                vec![EffectSpec::Primitive(EffectPrimitive::LifeGain {
                    amount: NumberExpr::Variable(NumberVariable::ChosenX),
                    recipient: EffectRecipient::AbilityController,
                })],
                None,
            ),
            "activated.controller_life_gain",
            "life.controller_numeric",
        )),
        Expr::ObjectProperty {
            object: ObjectRef::Query { objects, index: 0 },
            property: Property::Toughness,
            information: Information::CurrentOrLastKnown,
        } => {
            let ObjectSet::CostObjects {
                payment: PaymentRef::Activation,
                component,
                view: CostObjectView::Inputs,
                phase: ObjectPhase::Before,
            } = objects.as_ref()
            else {
                return None;
            };
            let component_index = u32::try_from(cost.parts.len().checked_sub(1)?).ok()?;
            if component.as_slice() != [component_index] {
                return None;
            }
            let (activation, payment) = activation::fixed_additional_cost(cost, limits)?;
            if payment
                != AdditionalCostSpec::Sacrifice(TargetSpecPredicate::PermanentTypes(vec![
                    PermanentType::Creature,
                ]))
            {
                return None;
            }
            Some(
                crate::compiler_activated::additional_cost::sacrificed_creature_toughness_life(
                    activation,
                    vec![payment],
                ),
            )
        }
        Expr::CountCounters {
            recipients,
            kind: Some(kind),
            information: Information::CurrentOrLastKnown,
        } if matches!(
            recipients.as_ref(),
            Recipients::Objects(ObjectSet::One(ObjectRef::Source))
        ) =>
        {
            let activation = activation::fixed_activation(cost, limits)?;
            (activation.source_disposition == ActivationSourceDisposition::Sacrifice)
                .then_some(())?;
            Some(crate::compiler_source_counters::source_counter_life(
                activation,
                permanents::counter(kind)?,
            ))
        }
        _ => {
            let effect = super::object_count::count_effect(
                amount,
                crate::ability_spec::ObjectCountConsumer::GainLife { to_target: false },
            )?;
            let (activation, additional) = activation::fixed_cost(cost, limits)?;
            Some((
                crate::AbilityAst::ActivatedEffects {
                    activation,
                    additional_costs: additional.into_iter().collect(),
                    targets: Vec::new(),
                    mode_choice: None,
                    effects: vec![effect],
                    duration: None,
                },
                "activated.controller_life_gain",
                "life.controller_numeric",
            ))
        }
    }
}
