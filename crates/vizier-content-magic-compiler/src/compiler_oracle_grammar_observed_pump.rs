//! Bind event-time observations separately from the temporary stat change.

use oracle_ir_grammar::model::{ir, mtg_types::CardType};

use crate::{
    AbilityAst, EffectCondition, EffectDuration, EffectRecipient, EffectSpec, NumberExpr,
    TargetSpecPredicate, TriggerConditionSpec, TriggerControllerScope, TriggerObservationCondition,
    TriggerStep, ability_spec, compiler_triggers,
};

use super::{Lowered, Source, conditions, single_operation, target_move, unannounced};

pub(super) fn fixed(
    event: &ir::EventSpec,
    power: NumberExpr,
    toughness: NumberExpr,
    source: Source<'_>,
) -> Option<Lowered> {
    use ir::{EventSpec, ObjectEvent, ObjectFilter, ObjectRef, PlayerRef, PlayerSet, SpellEvent};
    let labelled = |word: &str| source.clause.is_some_and(|clause| clause.starts_with(word));
    let duration = Some(EffectDuration::UntilEndOfTurn);
    match event {
        event if super::discard::controller_discards(event) => Some(
            crate::compiler_discard_trigger::source_modifier(source_pump(power, toughness)),
        ),
        EventSpec::Object {
            event: ObjectEvent::BecomesUntapped,
            objects: ObjectFilter::SameObject(ObjectRef::Source),
        } => compiler_triggers::inspired::trigger(
            Vec::new(),
            vec![source_pump(power, toughness)],
            duration,
            labelled("Inspired — "),
            false,
        ),
        event if saddled_attack(event) => {
            let mut ast =
                compiler_triggers::source_combat_pump::source_attack_pump(power, toughness);
            let AbilityAst::TriggeredEffects { trigger, .. } = &mut ast else {
                return None;
            };
            trigger.observation_condition = Some(TriggerObservationCondition::SourceSaddled);
            Some((
                ast,
                "trigger.source_attacks_pump",
                "modify.source_power_toughness_combat_attack_eot",
            ))
        }
        EventSpec::AnyOf(events) if cast_or_copy(events) => compiler_triggers::magecraft::trigger(
            vec![source_pump(power, toughness)],
            duration,
            labelled("Magecraft — "),
        ),
        EventSpec::Spell {
            event: SpellEvent::Cast,
            players: PlayerSet::One(PlayerRef::AbilityController),
            spells: ObjectFilter::AllOf(filters),
        } => compiler_triggers::repartee::trigger(
            vec![targeted_spell_type(filters)?],
            Vec::new(),
            vec![source_pump(power, toughness)],
            duration,
            labelled("Repartee — "),
        ),
        EventSpec::AnyOf(events) => {
            let (mut filter, syntax, mechanic) = blocking_participants(events)?;
            if let TargetSpecPredicate::PermanentColors(colors) = &mut filter
                && let [first, second] = colors.as_mut_slice()
            {
                // A union is unordered. Retain the order used by the printed renderer.
                let reverse = format!(
                    "{} and/or {}",
                    vizier_content_magic::color_name(*second),
                    vizier_content_magic::color_name(*first)
                );
                if source
                    .clause
                    .is_some_and(|clause| clause.contains(&reverse))
                {
                    std::mem::swap(first, second);
                }
            }
            Some(compiler_triggers::filtered_block_pump(
                filter, power, toughness, syntax, mechanic,
            ))
        }
        _ => None,
    }
}

pub(super) fn conditional(
    event: &ir::EventSpec,
    condition: &ir::Condition,
    announcement: &ir::Announcement,
    body: &ir::Program,
    source: Source<'_>,
) -> Option<Lowered> {
    use ir::{Condition, EventSpec, Expr, PlayerRef, PlayerSet};
    if !unannounced(announcement) {
        return None;
    }
    let operation = single_operation(body)?;
    match (event, condition) {
        (
            event,
            Condition::Compare {
                left: Expr::CountObjects(objects),
                test:
                    ir::NumberTest::Compare {
                        comparison: ir::Comparison::GreaterOrEqual,
                        value: Expr::Constant(minimum),
                    },
            },
        ) if source_attacks(event)
            && matches!(
                objects.as_ref(),
                ir::ObjectSet::Zone {
                    kind: ir::ObjectKind::Card,
                    scope: ir::ZoneScope::Players {
                        players: PlayerSet::One(PlayerRef::AbilityController),
                        zone: ir::EventZone::Hand,
                    },
                    filter: ir::ObjectFilter::Any,
                }
            ) =>
        {
            let ir::Operation::CreateContinuousEffect {
                source: ir::ObjectRef::Source,
                affected: ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::Source)),
                changes,
                duration: ir::Duration::EndOfTurn,
                evaluation: ir::EffectEvaluation::Snapshot,
            } = operation
            else {
                return None;
            };
            let [
                ir::Change::Pump {
                    power: Expr::Constant(power),
                    toughness: Expr::Constant(toughness),
                },
            ] = changes.as_slice()
            else {
                return None;
            };
            compiler_triggers::source_attack_hand_size::attack_pump(
                u32::try_from(*minimum).ok()?,
                NumberExpr::Constant(*power),
                NumberExpr::Constant(*toughness),
            )
        }
        (
            EventSpec::Turn {
                players: PlayerSet::One(PlayerRef::AbilityController),
                point: ir::TurnPoint::CombatBegins,
            },
            condition,
        ) => {
            let guard @ EffectCondition::ControllerDistinctCreaturePowersAtLeast(3) =
                conditions::lower(condition)?
            else {
                return None;
            };
            let (effect, duration) = if let Some(effect) = controller_life(operation) {
                (effect, None)
            } else {
                (
                    source_keyword(operation)?,
                    Some(EffectDuration::UntilEndOfTurn),
                )
            };
            let mut trigger = ability_spec::step_trigger_spec(
                TriggerStep::BeginningOfCombat,
                TriggerControllerScope::SourceController,
                crate::SourceTapCondition::Any,
            );
            trigger.intervening_condition = Some(TriggerConditionSpec::All(vec![guard]));
            Some((
                ability_spec::trigger_ast_with_duration(trigger, vec![effect], duration),
                "trigger.coven",
                "coven.trigger",
            ))
        }
        (
            event,
            Condition::PlayerDid {
                player: PlayerRef::AbilityController,
                event:
                    ir::PlayerHistory::AttackedWithTotalPower(
                        ir::Comparison::GreaterOrEqual,
                        Expr::Constant(amount),
                    ),
                window: ir::ObjectWindow::ThisCombat,
            },
        ) if source_attacks(event) && *amount >= 0 => {
            let (effect, duration) = if let Some(effect) = source_keyword(operation) {
                (effect, Some(EffectDuration::UntilEndOfTurn))
            } else {
                let (ir::ObjectSet::One(ir::ObjectRef::Source), counter, amount) =
                    super::counters::placement(operation)?
                else {
                    return None;
                };
                (amount > 0).then_some(())?;
                (
                    super::counters::effect(counter, amount, EffectRecipient::Source),
                    None,
                )
            };
            Some(compiler_triggers::pack_tactics::trigger(
                *amount,
                Vec::new(),
                vec![effect],
                duration,
                source
                    .clause
                    .is_some_and(|clause| clause.starts_with("Pack tactics — ")),
            ))
        }
        _ => None,
    }
}

fn source_keyword(operation: &ir::Operation) -> Option<EffectSpec> {
    use ir::ObjectRef;
    let ir::Operation::CreateContinuousEffect {
        source: ObjectRef::Source,
        affected: ir::EffectSubjects::Objects(ir::ObjectSet::One(ObjectRef::Source)),
        changes,
        duration: ir::Duration::EndOfTurn,
        evaluation: ir::EffectEvaluation::Snapshot,
    } = operation
    else {
        return None;
    };
    let [ir::Change::GrantKeyword(keyword)] = changes.as_slice() else {
        return None;
    };
    Some(EffectSpec::GrantKeyword {
        keyword: super::super::keywords::granted_flag(keyword)?,
        recipient: EffectRecipient::Source,
    })
}

pub(super) fn other_effect(
    event: &ir::EventSpec,
    operation: &ir::Operation,
    reminder: bool,
    source: Source<'_>,
) -> Option<Lowered> {
    use ir::{
        EventSpec, ObjectEvent, ObjectFilter, ObjectRef, Operation, PlayerRef, PlayerSet,
        SpellEvent,
    };
    match event {
        EventSpec::Object {
            event: ObjectEvent::BecomesUntapped,
            objects: ObjectFilter::SameObject(ObjectRef::Source),
        } => compiler_triggers::inspired::trigger(
            Vec::new(),
            vec![controller_life(operation)?],
            None,
            source
                .clause
                .is_some_and(|clause| clause.starts_with("Inspired — ")),
            false,
        ),
        EventSpec::Spell {
            event: SpellEvent::Cast,
            players: PlayerSet::One(PlayerRef::AbilityController),
            spells: ObjectFilter::AllOf(filters),
        } => {
            let kind = targeted_spell_type(filters)?;
            let Operation::PutCounters { placements } = operation else {
                return None;
            };
            let [
                ir::CounterPlacement {
                    recipients: ir::Recipients::Objects(ir::ObjectSet::One(ObjectRef::Source)),
                    kind: counter,
                    amount: ir::Expr::Constant(amount),
                    selection: None,
                },
            ] = placements.as_slice()
            else {
                return None;
            };
            if *amount <= 0 {
                return None;
            }
            compiler_triggers::repartee::trigger(
                vec![kind],
                Vec::new(),
                vec![super::counters::source_change(
                    super::permanents::counter(counter)?,
                    *amount,
                )],
                None,
                source
                    .clause
                    .is_some_and(|clause| clause.starts_with("Repartee — ")),
            )
        }
        event if saddled_attack(event) && matches!(operation, Operation::CreateTokens { .. }) => {
            let (AbilityAst::SpellEffects(spell), syntax, mechanic) =
                super::tokens::spell(operation, reminder, source.clause)?
            else {
                return None;
            };
            let mut trigger = ability_spec::step_trigger_spec(
                TriggerStep::Upkeep,
                TriggerControllerScope::Any,
                crate::SourceTapCondition::Any,
            );
            trigger.event = crate::TriggerEventKind::AttackersDeclared;
            trigger.step = None;
            trigger.subject = crate::TriggerSubject::Source;
            trigger.observation_condition = Some(TriggerObservationCondition::SourceSaddled);
            Some((
                ability_spec::trigger_ast_with_duration(trigger, spell.effects, spell.duration),
                syntax,
                mechanic,
            ))
        }
        _ => None,
    }
}

pub(super) fn controller_life(operation: &ir::Operation) -> Option<EffectSpec> {
    let ir::Operation::GainLife {
        players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
        amount: ir::Expr::Constant(amount),
    } = operation
    else {
        return None;
    };
    (*amount > 0).then_some(EffectSpec::Primitive(crate::EffectPrimitive::LifeGain {
        amount: NumberExpr::Constant(*amount),
        recipient: EffectRecipient::AbilityController,
    }))
}

pub(super) fn saddled_attack(event: &ir::EventSpec) -> bool {
    matches!(event, ir::EventSpec::Filtered {
        event,
        condition: ir::Condition::ObjectMatches {
            object: ir::ObjectRef::Source,
            filter: ir::ObjectFilter::State(ir::ObjectState::Saddled),
        },
    } if source_attacks(event))
}

fn source_pump(power: NumberExpr, toughness: NumberExpr) -> EffectSpec {
    EffectSpec::Pump {
        power,
        toughness,
        recipient: EffectRecipient::Source,
    }
}

fn source_attacks(event: &ir::EventSpec) -> bool {
    matches!(
        event,
        ir::EventSpec::Object {
            event: ir::ObjectEvent::Attacks,
            objects: ir::ObjectFilter::SameObject(ir::ObjectRef::Source),
        }
    )
}

fn instant_or_sorcery(filter: &ir::ObjectFilter) -> bool {
    use ir::ObjectFilter::{AnyOf, CardType as Type};
    matches!(filter, AnyOf(types) if matches!(types.as_slice(),
        [Type(CardType::Instant), Type(CardType::Sorcery)] |
        [Type(CardType::Sorcery), Type(CardType::Instant)]))
}

pub(super) fn cast_or_copy(events: &[ir::EventSpec]) -> bool {
    use ir::{EventSpec::Spell, PlayerRef::AbilityController, PlayerSet::One, SpellEvent};
    let [
        Spell {
            event: a,
            players: One(AbilityController),
            spells: a_spells,
        },
        Spell {
            event: b,
            players: One(AbilityController),
            spells: b_spells,
        },
    ] = events
    else {
        return false;
    };
    matches!(
        (a, b),
        (SpellEvent::Cast, SpellEvent::Copy) | (SpellEvent::Copy, SpellEvent::Cast)
    ) && instant_or_sorcery(a_spells)
        && instant_or_sorcery(b_spells)
}

pub(super) fn targeted_spell_type(filters: &[ir::ObjectFilter]) -> Option<crate::PermanentType> {
    use ir::{ObjectFilter::TargetsAny, ObjectSet, Recipients};
    let ([kind, TargetsAny(recipients)] | [TargetsAny(recipients), kind]) = filters else {
        return None;
    };
    if !instant_or_sorcery(kind) {
        return None;
    }
    let Recipients::Objects(ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter,
    }) = recipients.as_ref()
    else {
        return None;
    };
    target_move::type_filter(filter)
}

type BlockingFilter = (TargetSpecPredicate, &'static str, &'static str);

fn blocking_participants(events: &[ir::EventSpec]) -> Option<BlockingFilter> {
    use ir::PairEvent::{BecomesBlockedBy, Blocks};

    let [first, second] = events else {
        return None;
    };
    let (first, first_filter) = block_batch(first)?;
    let (second, second_filter) = block_batch(second)?;
    (matches!(
        (first, second),
        (Blocks, BecomesBlockedBy) | (BecomesBlockedBy, Blocks)
    ) && first_filter == second_filter)
        .then_some(first_filter)
}

fn block_batch(event: &ir::EventSpec) -> Option<(&ir::PairEvent, BlockingFilter)> {
    use ir::{EventSpec, ObjectFilter, ObjectRef};
    let EventSpec::Batch {
        event,
        per: ir::BatchPer::Subject,
        count: None,
        including: None,
    } = event
    else {
        return None;
    };
    let EventSpec::Pair {
        event,
        objects: ObjectFilter::SameObject(ObjectRef::Source),
        others,
    } = event.as_ref()
    else {
        return None;
    };
    Some((event, blocking_filter(others)?))
}

fn blocking_filter(filter: &ir::ObjectFilter) -> Option<BlockingFilter> {
    use ir::ObjectFilter::{AllOf, AnyOf, CardType as Type, Color, Subtype};
    if let Subtype(subtype) = filter {
        return Some((
            TargetSpecPredicate::PermanentSubtype(target_move::permanent_subtype(subtype)?),
            "trigger.source_combat_block_subtype_pump",
            "modify.source_power_toughness_combat_subtype_eot",
        ));
    }
    let AllOf(filters) = filter else {
        return None;
    };
    let ([Type(CardType::Creature), colors] | [colors, Type(CardType::Creature)]) =
        filters.as_slice()
    else {
        return None;
    };
    let color_filter = match colors {
        Color(color) => TargetSpecPredicate::PermanentColor(super::color(color)?),
        AnyOf(colors) => {
            let [Color(first), Color(second)] = colors.as_slice() else {
                return None;
            };
            let colors = [super::color(first)?, super::color(second)?];
            if colors[0] == colors[1] {
                return None;
            }
            TargetSpecPredicate::PermanentColors(colors.into())
        }
        _ => return None,
    };
    Some((
        color_filter,
        "trigger.source_combat_block_color_pump",
        "modify.source_power_toughness_combat_color_eot",
    ))
}
