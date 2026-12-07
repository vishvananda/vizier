//! Transform or flip the source using the existing layout programs.

use oracle_ir_grammar::model::ir;

use crate::TriggerConditionSpec;

use super::{Lowered, actions, activation, single_operation, unannounced};

pub(super) fn state_keyword_flip(
    event: &ir::EventSpec,
    operation: &ir::Operation,
) -> Option<Lowered> {
    use ir::{ObjectFilter, ObjectRef};
    let ir::EventSpec::ObjectBecomes(ObjectFilter::AllOf(filters)) = event else {
        return None;
    };
    let ([
        ObjectFilter::HasKeyword(keyword),
        ObjectFilter::SameObject(ObjectRef::Source),
    ]
    | [
        ObjectFilter::SameObject(ObjectRef::Source),
        ObjectFilter::HasKeyword(keyword),
    ]) = filters.as_slice()
    else {
        return None;
    };
    // SameObject(Source) binds the event subject to the permanent being flipped.
    let ir::KeywordAction::Flip {
        object: ObjectRef::EventSubject | ObjectRef::Source,
    } = actions::controller_action(operation)?
    else {
        return None;
    };
    Some(crate::compiler_flip::keyword_state(
        super::super::keywords::granted_flag(keyword)?,
    ))
}

pub(super) fn state_life_flip(event: &ir::EventSpec, operation: &ir::Operation) -> Option<Lowered> {
    use ir::{
        Comparison, Condition, Expr, NumberTest, ObjectRef, PlayerNumber, PlayerRef, PlayerSet,
    };
    let ir::EventSpec::State { condition } = event else {
        return None;
    };
    let Condition::ExistsPlayer {
        players: PlayerSet::One(PlayerRef::AbilityController),
        binding,
        condition,
    } = condition
    else {
        return None;
    };
    let Condition::Compare {
        left:
            Expr::PlayerNumber {
                player: PlayerRef::Bound(player),
                number: PlayerNumber::Life,
            },
        test:
            NumberTest::Compare {
                comparison: Comparison::GreaterOrEqual,
                value: Expr::Constant(minimum),
            },
    } = condition.as_ref()
    else {
        return None;
    };
    if player.0 != binding.0 || *minimum < 1 {
        return None;
    }
    if !matches!(
        actions::controller_action(operation),
        Some(ir::KeywordAction::Flip {
            object: ObjectRef::Source
        })
    ) {
        return None;
    }
    crate::compiler_flip::life_state(*minimum)
}

pub(super) fn activated(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    if !unannounced(announcement) {
        return None;
    }
    if let [
        ir::Instruction::Effect {
            operation: conversion,
            ..
        },
        ir::Instruction::Effect {
            operation: adapt, ..
        },
    ] = body.instructions.as_slice()
        && source_convert(conversion)
        && let Some(ir::KeywordAction::Adapt {
            amount: ir::Expr::Constant(amount),
            subject: None,
        }) = actions::controller_action(adapt)
        && *amount >= 0
    {
        let (activation, additional) = activation::fixed_cost(cost, limits)?;
        let mut ast = crate::ability_spec::activated_effects(
            activation,
            Vec::new(),
            vec![
                crate::EffectSpec::Transform {
                    recipient: crate::EffectRecipient::Source,
                },
                crate::compiler_adapt::effect_for_amount(*amount),
            ],
            None,
        );
        if let crate::AbilityAst::ActivatedEffects {
            additional_costs, ..
        } = &mut ast
        {
            additional_costs.extend(additional);
        }
        return Some((
            ast,
            "activated.convert_then_adapt",
            "layout.convert_then_adapt",
        ));
    }
    if matches!(
        actions::controller_action(single_operation(body)?),
        Some(ir::KeywordAction::Flip {
            object: ir::ObjectRef::Source
        })
    ) {
        let (activation, additional) = activation::fixed_cost(cost, limits)?;
        return Some(crate::compiler_flip::activation(activation, additional));
    }
    if source_convert(single_operation(body)?) {
        let (activation, additional) = activation::fixed_cost(cost, limits)?;
        return Some((
            crate::compiler_activated::transform::source_activation_parts(activation, additional),
            "activated.convert_source",
            "layout.convert",
        ));
    }
    if !transforms_source(body) {
        return None;
    }
    let (activation, additional) = activation::fixed_cost(cost, limits)?;
    Some((
        crate::compiler_activated::transform::source_activation_parts(activation, additional),
        "activated.transform_source",
        "layout.transform",
    ))
}

pub(super) fn optional_controlled_entry(
    event: &ir::EventSpec,
    operation: &ir::Operation,
) -> Option<Lowered> {
    let ir::ObjectFilter::Subtype(subtype) = super::entry_matching::entry_filter(event, false)?
    else {
        return None;
    };
    if !matches!(
        actions::controller_action(operation),
        Some(ir::KeywordAction::Transform {
            object: ir::ObjectRef::EventSubject
        })
    ) {
        return None;
    }
    let subtype = super::target_move::permanent_subtype_label(subtype)?;
    let mut ast = crate::compiler_triggers::source_entry_trigger_ast(
        None,
        Some(crate::TargetSpecPredicate::PermanentSubtype(
            subtype.to_owned(),
        )),
        vec![crate::EffectSpec::Primitive(
            crate::EffectPrimitive::Optional {
                chooser: None,
                effects: vec![Box::new(crate::EffectSpec::Transform {
                    recipient: crate::EffectRecipient::TriggerEventObject,
                })],
            },
        )],
    );
    let crate::AbilityAst::TriggeredEffects { trigger, .. } = &mut ast else {
        return None;
    };
    trigger.subject = crate::TriggerSubject::Any;
    trigger.controller_scope = crate::TriggerControllerScope::SourceController;
    Some((
        ast,
        "trigger.controlled_subtype_entry_optional_transform",
        "trigger.controlled_subtype_entry_optional_transform",
    ))
}

pub(super) fn source_convert(operation: &ir::Operation) -> bool {
    matches!(
        actions::controller_action(operation),
        Some(ir::KeywordAction::Convert {
            object: ir::ObjectRef::Source
        })
    )
}

pub(super) fn upkeep(
    event: &ir::EventSpec,
    condition: &ir::Condition,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    if !matches!(
        event,
        ir::EventSpec::Turn {
            point: ir::TurnPoint::UpkeepBegins,
            players: ir::PlayerSet::All,
        }
    ) || !unannounced(announcement)
        || !transforms_source(body)
    {
        return None;
    }
    let condition = match condition {
        ir::Condition::ExistsPlayer {
            players: ir::PlayerSet::All,
            binding,
            condition,
        } => {
            let (
                ir::PlayerSet::One(ir::PlayerRef::Bound(caster)),
                ir::Comparison::GreaterOrEqual,
                2,
            ) = cast_count(condition)?
            else {
                return None;
            };
            if caster.0 != binding.0 {
                return None;
            }
            TriggerConditionSpec::PlayerCastTwoOrMoreSpellsLastTurn
        }
        condition => {
            if !matches!(
                cast_count(condition)?,
                (ir::PlayerSet::All, ir::Comparison::Equal, 0)
            ) {
                return None;
            }
            TriggerConditionSpec::NoSpellsCastLastTurn
        }
    };
    Some(crate::compiler_triggers::upkeep_transform::previous_turn_spells(condition))
}

fn cast_count(condition: &ir::Condition) -> Option<(&ir::PlayerSet, &ir::Comparison, i64)> {
    let ir::Condition::Compare {
        left:
            ir::Expr::EventHistory {
                event,
                window: ir::HistoryWindow::LastTurn,
                measure: ir::HistoryMeasure::Occurrences,
            },
        test:
            ir::NumberTest::Compare {
                comparison: actual,
                value: ir::Expr::Constant(value),
            },
    } = condition
    else {
        return None;
    };
    let ir::EventSpec::Spell {
        event: ir::SpellEvent::Cast,
        players,
        spells: ir::ObjectFilter::Any,
    } = event.as_ref()
    else {
        return None;
    };
    Some((players, actual, *value))
}

fn transforms_source(body: &ir::Program) -> bool {
    matches!(
        single_operation(body).and_then(actions::controller_action),
        Some(ir::KeywordAction::Transform {
            object: ir::ObjectRef::Source,
        })
    )
}
