//! Resolution branches on source entry and on the triggering spell's payment.

use super::super::{
    Lowered, Source, conditions, counters, is_source_entry, single_announced_target,
    single_operation, spell_program, unannounced,
};
use crate::{
    AbilityAst, EffectCondition, EffectRecipient, EffectSpec, PermanentType, TargetSpec,
    TargetSpecPredicate, TriggerControllerScope,
};
use oracle_ir_grammar::model::{ir, mtg_types::CardType};
use spell_program::branches::branch;

pub(super) fn lower(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    body: &ir::Program,
    source_type: Option<PermanentType>,
    source: Source<'_>,
) -> Option<Lowered> {
    if unannounced(announcement)
        && let Some(lowered) = opus_counter_then_mana(event, body, source)
            .or_else(|| opus_draw_then_discard_unless_paid(event, body, source))
            .or_else(|| super::super::parley::source_attack(event, body, source))
            .or_else(|| super::super::turn_damage::tap_land_damage(event, announcement, body))
            .or_else(|| attached_attack_threshold(event, body))
            .or_else(|| upkeep_counter_threshold(event, body))
            .or_else(|| upkeep_combat_counter(event, body))
    {
        return Some(lowered);
    }
    let [
        ir::Instruction::If {
            condition,
            then,
            otherwise,
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let operation = single_operation(then)?;
    let labelled = |label| {
        source
            .clause
            .is_some_and(|clause| clause.starts_with(label))
    };
    if otherwise.instructions.is_empty() && unannounced(announcement) && is_source_entry(event) {
        return match conditions::lower(condition)? {
            EffectCondition::SourceControllerGainedLifeThisTurn => {
                infusion_counters(operation, labelled("Infusion — "))
            }
            EffectCondition::Not(guard) if source_type == Some(PermanentType::Creature) => {
                let EffectCondition::OpponentCountersAtLeast(threshold) = *guard else {
                    return None;
                };
                sacrifice_unless_poison(operation, threshold)
            }
            _ => None,
        };
    }
    opus(
        event,
        announcement,
        condition,
        operation,
        single_operation(otherwise)?,
        labelled("Opus — "),
    )
}

fn opus_draw_then_discard_unless_paid(
    event: &ir::EventSpec,
    body: &ir::Program,
    source: Source<'_>,
) -> Option<Lowered> {
    use crate::{EffectPrimitive, NumberExpr};
    use ir::{
        Expr::Constant, Instruction, Operation, PlayerRef::AbilityController, PlayerSet::One,
    };

    let [
        Instruction::Effect {
            operation:
                Operation::Draw {
                    players: One(AbilityController),
                    amount: Constant(draw),
                },
            ..
        },
        Instruction::If {
            condition: ir::Condition::Not(paid),
            then,
            otherwise,
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if !otherwise.instructions.is_empty() || !opus_event(event) {
        return None;
    }
    let Operation::Discard {
        players: One(AbilityController),
        amount: Constant(discard),
        random: false,
    } = single_operation(then)?
    else {
        return None;
    };
    let draw = EffectSpec::Primitive(EffectPrimitive::Draw {
        count: NumberExpr::Constant(i64::from(spell_program::bounded_count(*draw)?)),
        recipient: EffectRecipient::AbilityController,
    });
    let discard = EffectSpec::Primitive(EffectPrimitive::ChosenDiscard {
        count: NumberExpr::Constant(i64::from(spell_program::bounded_count(*discard)?)),
        player: EffectRecipient::AbilityController,
        chooser: EffectRecipient::AbilityController,
    });
    let mut ast = crate::compiler_triggers::spell_cast::spell_cast_trigger_ast(
        opus_predicate(),
        TriggerControllerScope::SourceController,
        None,
        draw,
    );
    let AbilityAst::TriggeredEffects { effects, .. } = &mut ast else {
        return None;
    };
    effects.push(branch(
        EffectCondition::Not(Box::new(EffectCondition::TriggeringSpellManaSpentAtLeast(
            opus_minimum(paid)?,
        ))),
        discard,
        None,
    ));
    Some((
        ast,
        "trigger.cast_payment",
        if source
            .clause
            .is_some_and(|clause| clause.starts_with("Opus — "))
        {
            "trigger.opus"
        } else {
            "trigger.cast_payment"
        },
    ))
}

fn upkeep_combat_counter(event: &ir::EventSpec, body: &ir::Program) -> Option<Lowered> {
    use ir::{
        Condition, Count, CounterAmount,
        Expr::Constant,
        Instruction, ObjectFilter,
        ObjectHistory::{Blocked, WasBlocked},
        ObjectRef::Source,
        ObjectSet,
        ObjectWindow::SinceLastUpkeepOf,
        PlayerRef::AbilityController,
        PlayerSet::One,
    };
    if !matches!(
        event,
        ir::EventSpec::Turn {
            point: ir::TurnPoint::UpkeepBegins,
            players: One(AbilityController),
        }
    ) {
        return None;
    }
    let [
        Instruction::If {
            condition:
                Condition::ObjectMatches {
                    object: Source,
                    filter: ObjectFilter::AnyOf(filters),
                },
            then,
            otherwise,
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if !matches!(
        filters.as_slice(),
        [
            ObjectFilter::History {
                event: Blocked,
                window: SinceLastUpkeepOf(AbilityController)
            },
            ObjectFilter::History {
                event: WasBlocked,
                window: SinceLastUpkeepOf(AbilityController)
            }
        ] | [
            ObjectFilter::History {
                event: WasBlocked,
                window: SinceLastUpkeepOf(AbilityController)
            },
            ObjectFilter::History {
                event: Blocked,
                window: SinceLastUpkeepOf(AbilityController)
            }
        ]
    ) {
        return None;
    }
    let (ObjectSet::One(Source), counter, 1) = counters::placement(single_operation(then)?)? else {
        return None;
    };
    let (removed, CounterAmount::Count(Count::Exactly(Constant(1)))) =
        counters::remove_source(single_operation(otherwise)?)?
    else {
        return None;
    };
    if counter != removed {
        return None;
    }
    let trigger = crate::ability_spec::step_trigger_spec(
        crate::TriggerStep::Upkeep,
        TriggerControllerScope::SourceController,
        crate::SourceTapCondition::Any,
    );
    Some(crate::compiler_source_counters::upkeep_source_combat_counter(trigger, counter))
}

fn upkeep_counter_threshold(event: &ir::EventSpec, body: &ir::Program) -> Option<Lowered> {
    use ir::{
        Comparison, Condition, Expr::Constant, Instruction, ObjectFilter, ObjectRef::Source,
        ObjectSet, Operation, PlayerRef::AbilityController, PlayerSet::One,
    };
    if !matches!(
        event,
        ir::EventSpec::Turn {
            point: ir::TurnPoint::UpkeepBegins,
            players: One(AbilityController),
        }
    ) {
        return None;
    }
    let [
        Instruction::Effect { operation, .. },
        Instruction::If {
            condition:
                Condition::ObjectMatches {
                    object: Source,
                    filter:
                        ObjectFilter::Counters {
                            kind: Some(kind),
                            comparison: Comparison::GreaterOrEqual,
                            value: Constant(minimum),
                        },
                },
            then,
            otherwise,
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let (ObjectSet::One(Source), counter, 1) = counters::placement(operation)? else {
        return None;
    };
    if super::super::counter(kind)? != counter
        || !otherwise.instructions.is_empty()
        || !matches!(
            single_operation(then),
            Some(Operation::Destroy {
                objects: ObjectSet::One(Source),
                regeneration: true,
            })
        )
    {
        return None;
    }
    let threshold = u32::try_from(*minimum).ok().filter(|count| *count > 0)?;
    Some(crate::compiler_source_counters::upkeep_counter_then_destroy(counter, threshold))
}

fn attached_attack_threshold(event: &ir::EventSpec, body: &ir::Program) -> Option<Lowered> {
    use ir::{
        Comparison, Condition, Expr::Constant, Instruction, ObjectFilter, ObjectRef, ObjectSet,
        Operation, PlayerRef::AbilityController, PlayerSet::One,
    };
    if !matches!(event, ir::EventSpec::Object {
        event: ir::ObjectEvent::Attacks,
        objects: ObjectFilter::SameObject(ObjectRef::AttachedTo(object)),
    } if matches!(object.as_ref(), ObjectRef::Source))
    {
        return None;
    }
    let [
        Instruction::Effect { operation, .. },
        Instruction::If {
            condition:
                Condition::ObjectMatches {
                    object: ObjectRef::EventSubject,
                    filter:
                        ObjectFilter::Counters {
                            kind,
                            comparison: Comparison::GreaterOrEqual,
                            value: Constant(minimum),
                        },
                },
            then,
            otherwise,
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let (ObjectSet::One(ObjectRef::EventSubject), crate::CounterKind::PlusOnePlusOne, 1) =
        counters::placement(operation)?
    else {
        return None;
    };
    if super::super::counter(kind.as_ref()?)? != crate::CounterKind::PlusOnePlusOne
        || !otherwise.instructions.is_empty()
        || !matches!(
            single_operation(then),
            Some(Operation::Sacrifice {
                players: One(AbilityController),
                objects: ObjectSet::One(ObjectRef::Source),
                choose: None
            })
        )
    {
        return None;
    }
    let threshold = u32::try_from(*minimum).ok().filter(|count| *count > 0)?;
    Some(crate::compiler_triggers::attached_aura_sacrifice::attack_counter_threshold(threshold))
}

fn opus_counter_then_mana(
    event: &ir::EventSpec,
    body: &ir::Program,
    source: Source<'_>,
) -> Option<Lowered> {
    use ir::{
        Expr::Constant, Instruction, ManaProduction, ObjectRef, ObjectSet, Operation,
        PlayerRef::AbilityController, PlayerSet::One,
    };
    let [
        Instruction::Effect { operation, .. },
        Instruction::If {
            condition,
            then,
            otherwise,
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if !otherwise.instructions.is_empty() || !opus_event(event) {
        return None;
    }
    let (ObjectSet::One(ObjectRef::Source), counter, count) = counters::placement(operation)?
    else {
        return None;
    };
    if count <= 0 {
        return None;
    }
    let Operation::AddMana {
        players: One(AbilityController),
        restriction: None,
        mana:
            ManaProduction::Repeat {
                amount:
                    ir::Expr::ObjectProperty {
                        object: ObjectRef::Source,
                        property: ir::Property::Power,
                        information: ir::Information::CurrentOrLastKnown,
                    },
                production,
                choice: ir::ManaChoiceTiming::Once,
            },
    } = single_operation(then)?
    else {
        return None;
    };
    let ManaProduction::Amount {
        color,
        amount: Constant(1),
    } = production.as_ref()
    else {
        return None;
    };
    let enhanced =
        crate::compiler_source_power_mana::source_power_mana(super::super::color(color)?);
    let mut ast = crate::compiler_triggers::spell_cast::spell_cast_trigger_ast(
        opus_predicate(),
        TriggerControllerScope::SourceController,
        None,
        counters::source_change(counter, count),
    );
    let AbilityAst::TriggeredEffects { effects, .. } = &mut ast else {
        return None;
    };
    effects.push(branch(
        EffectCondition::TriggeringSpellManaSpentAtLeast(opus_minimum(condition)?),
        enhanced,
        None,
    ));
    Some((
        ast,
        "trigger.cast_payment",
        if source
            .clause
            .is_some_and(|clause| clause.starts_with("Opus — "))
        {
            "trigger.opus"
        } else {
            "trigger.cast_payment"
        },
    ))
}

fn infusion_counters(operation: &ir::Operation, labelled: bool) -> Option<Lowered> {
    let (ir::ObjectSet::One(ir::ObjectRef::Source), counter, count) =
        counters::placement(operation)?
    else {
        return None;
    };
    (count > 0).then_some((
        crate::compiler_triggers::source_entry_trigger_ast(
            None,
            None,
            vec![branch(
                EffectCondition::SourceControllerGainedLifeThisTurn,
                counters::source_change(counter, count),
                None,
            )],
        ),
        "trigger.infusion",
        if labelled {
            "infusion.trigger"
        } else {
            "life_gain_history.trigger"
        },
    ))
}

fn sacrifice_unless_poison(
    operation: &ir::Operation,
    threshold: vizier_content_magic::OpponentCounterThreshold,
) -> Option<Lowered> {
    use crate::compiler_triggers::ice::{ZoneSacrifice, zone_sacrifice};

    let ir::Operation::Sacrifice {
        players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
        objects:
            ir::ObjectSet::Zone {
                kind: ir::ObjectKind::Permanent,
                scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                filter: ir::ObjectFilter::CardType(CardType::Creature),
            },
        choose: Some(ir::Count::AsManyAsCan(ir::Expr::Constant(1))),
    } = operation
    else {
        return None;
    };
    let (mut ast, _, mechanic) = zone_sacrifice(ZoneSacrifice::SourceCreatureEntry);
    let AbilityAst::TriggeredEffects { trigger, .. } = &mut ast else {
        return None;
    };
    trigger
        .resolution_sacrifice
        .as_mut()?
        .unless_opponent_counters = Some(threshold);
    Some((ast, "trigger.corrupted_sacrifice", mechanic))
}

fn opus(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    condition: &ir::Condition,
    enhanced: &ir::Operation,
    normal: &ir::Operation,
    labelled: bool,
) -> Option<Lowered> {
    if !opus_event(event) {
        return None;
    }
    let minimum = opus_minimum(condition)?;
    let (targets, enhanced, normal) = opus_branches(announcement, enhanced, normal)?;
    Some((
        crate::compiler_triggers::spell_cast::spell_cast_trigger_ast_with_targets(
            opus_predicate(),
            TriggerControllerScope::SourceController,
            None,
            targets,
            branch(
                EffectCondition::TriggeringSpellManaSpentAtLeast(minimum),
                enhanced,
                Some(normal),
            ),
        ),
        "trigger.cast_payment",
        if labelled {
            "trigger.opus"
        } else {
            "trigger.cast_payment"
        },
    ))
}

fn opus_predicate() -> TargetSpecPredicate {
    TargetSpecPredicate::SpellCardTypes(vec!["Instant".to_owned(), "Sorcery".to_owned()])
}

fn opus_event(event: &ir::EventSpec) -> bool {
    use ir::{ObjectFilter::CardType as Type, PlayerRef::AbilityController, PlayerSet::One};
    let ir::EventSpec::Spell {
        event: ir::SpellEvent::Cast,
        players: One(AbilityController),
        spells: ir::ObjectFilter::AnyOf(types),
    } = event
    else {
        return false;
    };
    matches!(
        types.as_slice(),
        [Type(CardType::Instant), Type(CardType::Sorcery)]
            | [Type(CardType::Sorcery), Type(CardType::Instant)]
    )
}

fn opus_minimum(condition: &ir::Condition) -> Option<u32> {
    let ir::Condition::Compare {
        left:
            ir::Expr::ManaSpent {
                object: ir::ObjectRef::EventSubject,
                filter:
                    ir::SpentManaFilter {
                        colors: None,
                        snow: false,
                    },
                aggregation: ir::SpentManaAggregation::Count,
            },
        test:
            ir::NumberTest::Compare {
                comparison: ir::Comparison::GreaterOrEqual,
                value: ir::Expr::Constant(minimum),
            },
    } = condition
    else {
        return None;
    };
    u32::try_from(*minimum).ok().filter(|count| *count > 0)
}

fn opus_branches(
    announcement: &ir::Announcement,
    enhanced: &ir::Operation,
    normal: &ir::Operation,
) -> Option<(Vec<TargetSpec>, EffectSpec, EffectSpec)> {
    if unannounced(announcement) {
        let (ir::ObjectSet::One(ir::ObjectRef::Source), kind, enhanced) =
            counters::placement(enhanced)?
        else {
            return None;
        };
        let (ir::ObjectSet::One(ir::ObjectRef::Source), normal_kind, normal) =
            counters::placement(normal)?
        else {
            return None;
        };
        return (kind == normal_kind && enhanced > 0 && normal > 0).then_some((
            Vec::new(),
            counters::source_change(kind, enhanced),
            counters::source_change(kind, normal),
        ));
    }
    let target = single_announced_target(announcement)?;
    let mill = |operation: &ir::Operation| {
        let ir::Operation::Mill {
            players,
            amount: ir::Expr::Constant(count),
        } = operation
        else {
            return None;
        };
        if !spell_program::first_player(players) {
            return None;
        }
        let count = spell_program::bounded_count(*count)?;
        Some(EffectSpec::Primitive(crate::EffectPrimitive::Mill {
            count: crate::NumberExpr::Constant(i64::from(count)),
            recipient: EffectRecipient::Target,
        }))
    };
    spell_program::plain_player(target).then_some(())?;
    Some((
        vec![crate::ability_spec::one(TargetSpecPredicate::Player)],
        mill(enhanced)?,
        mill(normal)?,
    ))
}
