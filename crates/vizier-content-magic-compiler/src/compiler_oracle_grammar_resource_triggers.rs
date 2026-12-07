//! Fixed draws and life gains use the event's own source and player bindings.

use oracle_ir_grammar::model::{ir, mtg_types::CardType};

use crate::{
    AbilityAst, EffectCondition, EffectPrimitive, EffectRecipient, EffectSpec, HandSizeDifference,
    NumberExpr, NumberQuery, SourceTapCondition, TriggerConditionSpec, TriggerControllerScope,
    TriggerEffect, TriggerPlayer, TriggerStep, ability_spec, compiler_triggers,
};

use super::{
    Lowered, Source, conditions, is_source_entry, observed_pump, single_operation, unannounced,
};
use ir::{
    Condition, EventSpec, EventZone, Expr,
    Expr::Constant,
    ObjectFilter as Filter, ObjectRef, ObjectSet, Operation,
    PlayerRef::{self, AbilityController},
    PlayerSet::{self, One},
    TurnPoint,
};

pub(super) fn lower(
    event: &EventSpec,
    announcement: &ir::Announcement,
    body: &ir::Program,
    source: Source<'_>,
) -> Option<Lowered> {
    if !unannounced(announcement) {
        return None;
    }
    if let Some(lowered) = draw_then_blight(event, body) {
        return Some(lowered);
    }
    let operation = single_operation(body)?;
    let labelled = |word: &str| source.clause.is_some_and(|clause| clause.starts_with(word));
    if let EventSpec::AnyOf(events) = event
        && observed_pump::cast_or_copy(events)
    {
        let effect = draw(operation).or_else(|| observed_pump::controller_life(operation))?;
        return compiler_triggers::magecraft::trigger(vec![effect], None, labelled("Magecraft — "));
    }
    if matches!(
        event,
        EventSpec::Object {
            event: ir::ObjectEvent::BecomesUntapped,
            objects: Filter::SameObject(ObjectRef::Source),
        }
    ) {
        return compiler_triggers::inspired::trigger(
            Vec::new(),
            vec![draw(operation)?],
            None,
            labelled("Inspired — "),
            false,
        );
    }
    if matches!(event, EventSpec::Spell {
        event: ir::SpellEvent::Cast, players: One(AbilityController), spells: Filter::TargetsAny(recipients),
    } if matches!(recipients.as_ref(), ir::Recipients::Objects(ObjectSet::One(ObjectRef::Source))))
    {
        let effect = draw(operation).or_else(|| gain_amount(operation).map(life_change))?;
        return Some(compiler_triggers::heroic::trigger(
            vec![effect],
            labelled("Heroic — "),
        ));
    }
    if is_source_entry(event) {
        return counted_entry(operation, labelled("Undergrowth — "));
    }
    life(event, operation)
}

fn draw_then_blight(event: &EventSpec, body: &ir::Program) -> Option<Lowered> {
    use ir::Instruction::Effect;
    if !matches!(
        event,
        EventSpec::Turn {
            point: TurnPoint::EndStepBegins,
            players: One(AbilityController)
        }
    ) {
        return None;
    }
    let [
        Effect {
            operation: cards, ..
        },
        Effect {
            operation:
                Operation::Keyword {
                    actor: One(AbilityController),
                    action:
                        ir::KeywordAction::Blight {
                            amount: Constant(amount),
                        },
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let count = super::spell_program::branches::draw_count(cards)?;
    let amount = super::spell_program::bounded_count(*amount)?;
    Some(crate::compiler_blight::step_trigger(
        TriggerStep::End,
        TriggerControllerScope::SourceController,
        vec![
            super::spell_program::branches::draw(count),
            EffectSpec::PerformBlight { amount },
        ],
    ))
}

fn life(event: &EventSpec, operation: &Operation) -> Option<Lowered> {
    if matches!(
        event,
        EventSpec::Turn {
            point: TurnPoint::UpkeepBegins,
            players: One(AbilityController)
        }
    ) {
        let Operation::GainLife {
            players: One(AbilityController),
            amount,
        } = operation
        else {
            return None;
        };
        let difference = hand_size_difference(amount, |owner| matches!(owner, AbilityController))?;
        return Some((
            step(
                TriggerStep::Upkeep,
                EffectSpec::TriggerPlayerChange {
                    effect: TriggerEffect::PlayerChangeByHandSize {
                        player: TriggerPlayer::AbilityController,
                        proposal: vizier_rules::ProposalKind::LifeChange,
                        difference,
                    },
                },
            ),
            "trigger.controller_upkeep_hand_size_change",
            "trigger.upkeep_ability_controller_dynamic_hand_change",
        ));
    }
    let amount = gain_amount(operation)?;
    if let Some(subtype) = super::optional_triggers::opponent_subtype_tap(event) {
        return Some((
            ability_spec::opponent_subtype_controller_life(subtype, amount),
            "trigger.opponent_subtype_becomes_tapped_gain_life",
            "trigger.opponent_permanent_tap_controller_life",
        ));
    }
    if matches!(
        event,
        EventSpec::Object {
            event: ir::ObjectEvent::AttacksAndIsNotBlocked,
            objects: Filter::SameObject(ObjectRef::Source),
        }
    ) {
        return Some(compiler_triggers::early_expansion::unblocked_gain_life(
            amount,
        ));
    }
    let EventSpec::ZoneChange {
        from: None,
        to: EventZone::Battlefield,
        objects: Filter::AllOf(filters),
    } = event
    else {
        return None;
    };
    let excluded = |f: &Filter| matches!(f, Filter::Not(inner) if matches!(inner.as_ref(), Filter::SameObject(ObjectRef::Source)));
    let creature = |f: &Filter| matches!(f, Filter::CardType(CardType::Creature));
    let controlled = |f: &Filter| matches!(f, Filter::ControlledBy(One(AbilityController)));
    if !filters.iter().any(excluded) || !filters.iter().any(creature) {
        return None;
    }
    let scope = match filters.len() {
        2 => TriggerControllerScope::Any,
        3 if filters.iter().any(controlled) => TriggerControllerScope::SourceController,
        _ => return None,
    };
    Some(compiler_triggers::another_creature_enters_gain_life(
        scope, amount,
    ))
}

pub(super) fn hand_size_difference(
    amount: &Expr,
    is_hand_owner: impl Fn(&PlayerRef) -> bool,
) -> Option<HandSizeDifference> {
    let Expr::Subtract(left, right) = amount else {
        return None;
    };
    let hand_count = |expr: &Expr| {
        matches!(expr, Expr::CountObjects(objects) if matches!(objects.as_ref(), ObjectSet::Zone {
            kind: ir::ObjectKind::Card,
            scope: ir::ZoneScope::Players { players: One(owner), zone: EventZone::Hand },
            filter: Filter::Any,
        } if is_hand_owner(owner)))
    };
    match (left.as_ref(), right.as_ref()) {
        (Constant(number), count) if *number >= 0 && hand_count(count) => {
            Some(HandSizeDifference::ConstantMinusHandSize(*number))
        }
        (count, Constant(number)) if *number >= 0 && hand_count(count) => {
            Some(HandSizeDifference::HandSizeMinus(*number))
        }
        _ => None,
    }
}

fn counted_entry(operation: &Operation, labelled: bool) -> Option<Lowered> {
    if let Operation::Draw {
        players: One(AbilityController),
        amount: Expr::CountObjects(objects),
    } = operation
    {
        let counter = super::permanents::countered_controlled_creatures(objects)?;
        let effect = draw_effect(NumberExpr::Extension(
            NumberQuery::ControlledCreaturesWithCounterCount(counter),
        ));
        return Some((
            entry(effect),
            "trigger.enters_draw_countered_creatures",
            "trigger.enters_draw_countered_creatures",
        ));
    }
    let Operation::GainLife { players, amount } = operation else {
        return None;
    };
    let effect = super::object_count::life_gain(players, amount, false)?;
    let (syntax, mechanic) = if labelled {
        ("count.graveyard_cards", "undergrowth.life")
    } else {
        (
            "trigger.source_enters_controller_life",
            "trigger.source_entry_controller_life",
        )
    };
    Some((entry(effect), syntax, mechanic))
}

pub(super) fn graveyard_count(expr: &Expr) -> Option<crate::PermanentType> {
    super::object_count::single_graveyard_type(expr)
}

pub(super) fn conditional(
    event: &EventSpec,
    condition: &Condition,
    announcement: &ir::Announcement,
    body: &ir::Program,
    source: Source<'_>,
) -> Option<Lowered> {
    if !unannounced(announcement) {
        return None;
    }
    let operation = single_operation(body)?;
    let labelled = |word: &str| source.clause.is_some_and(|clause| clause.starts_with(word));
    if matches!(
        event,
        EventSpec::Turn {
            point: TurnPoint::DrawStepBegins,
            players: PlayerSet::All
        }
    ) && matches!(condition, Condition::ObjectMatches { object: ObjectRef::Source, filter: Filter::Not(inner) }
            if matches!(inner.as_ref(), Filter::Tapped))
        && let Operation::Draw {
            players: One(PlayerRef::EventSubject),
            amount: Constant(count),
        } = operation
    {
        let count = u32::from(super::spell_program::bounded_count(*count)?);
        return Some((
            ability_spec::step_trigger_ast(
                TriggerStep::Draw,
                TriggerControllerScope::Any,
                SourceTapCondition::Untapped,
                EffectSpec::TriggerPlayerDraw {
                    player: TriggerPlayer::ActivePlayer,
                    count,
                },
            ),
            "trigger.each_player_draw_step_untapped_draw",
            "trigger.draw_step_active_player_draw",
        ));
    }
    if is_source_entry(event) {
        if matches!(
            conditions::lower(condition),
            Some(EffectCondition::SourceControllerPermanentLeftBattlefieldThisTurn)
        ) && let Some(effect) = super::mana::entry_effect(operation, source.clause)
        {
            let word = if labelled("Revolt — ") {
                Some("revolt")
            } else if labelled("Disappear — ") {
                Some("disappear")
            } else {
                None
            };
            return crate::compiler_revolt::departure_trigger(entry(effect), "", word);
        }
        let (guard, syntax, mechanic) = entry_guard(condition, labelled)?;
        let mut ast = entry(
            draw(operation)
                .or_else(|| gain_amount(operation).map(life_change))
                .or_else(|| super::mana::entry_effect(operation, source.clause))?,
        );
        set_guard(&mut ast, guard)?;
        return Some((ast, syntax, mechanic));
    }
    let EventSpec::Turn {
        point,
        players: One(AbilityController),
    } = event
    else {
        return None;
    };
    let effect = draw(operation).or_else(|| commander_effect(condition, operation))?;
    let (step_kind, guard, syntax, mechanic) = match point {
        TurnPoint::EndStepBegins if creature_died(condition) => (
            TriggerStep::End,
            death_condition(),
            "trigger.morbid",
            if labelled("Morbid — ") {
                "morbid.trigger"
            } else {
                "death_history.trigger"
            },
        ),
        TurnPoint::EndStepBegins if celebrated(condition) => (
            TriggerStep::End,
            TriggerConditionSpec::SourceControllerCelebration,
            "trigger.celebration",
            if labelled("Celebration — ") {
                "celebration.trigger"
            } else {
                "entry_history.trigger"
            },
        ),
        TurnPoint::CombatBegins
            if matches!(
                conditions::lower(condition),
                Some(EffectCondition::SourceControllerControlsOwnCommander)
            ) =>
        {
            (
                TriggerStep::BeginningOfCombat,
                TriggerConditionSpec::All(vec![
                    EffectCondition::SourceControllerControlsOwnCommander,
                ]),
                "trigger.commander_control",
                if labelled("Lieutenant — ") {
                    "lieutenant.trigger"
                } else {
                    "commander_control.trigger"
                },
            )
        }
        _ => return None,
    };
    let mut ast = step(step_kind, effect);
    set_guard(&mut ast, guard)?;
    Some((ast, syntax, mechanic))
}

fn commander_effect(condition: &Condition, operation: &Operation) -> Option<EffectSpec> {
    if conditions::lower(condition)? != EffectCondition::SourceControllerControlsOwnCommander {
        return None;
    }
    if let Operation::LoseLife {
        players: ir::PlayerSet::OpponentsOf(AbilityController),
        amount: Constant(amount),
    } = operation
        && *amount > 0
    {
        return Some(EffectSpec::LoseLife {
            amount: NumberExpr::Constant(*amount),
            recipient: EffectRecipient::OpponentsOfAbilityController,
        });
    }
    let (AbilityAst::SpellEffects(spell), _, _) = super::counters::object_set_spell(operation)?
    else {
        return None;
    };
    let [effect @ EffectSpec::Primitive(EffectPrimitive::PlaceCountersOnSet { selection, .. })] =
        spell.effects.as_slice()
    else {
        return None;
    };
    (selection.selector.controller == Some(EffectRecipient::AbilityController))
        .then(|| effect.clone())
}

fn entry_guard(
    condition: &Condition,
    labelled: impl Fn(&str) -> bool,
) -> Option<(TriggerConditionSpec, &'static str, &'static str)> {
    if creature_died(condition) {
        return Some((
            death_condition(),
            "trigger.morbid",
            if labelled("Morbid — ") {
                "morbid.trigger"
            } else {
                "death_history.trigger"
            },
        ));
    }
    if past_event(condition, 1).is_some_and(|event| {
        matches!(
            event,
            EventSpec::Player {
                event: ir::PlayerEvent::Attacks,
                players: One(AbilityController),
                objects: None,
            }
        )
    }) {
        return Some((
            TriggerConditionSpec::SourceControllerAttackedThisTurn,
            "trigger.raid",
            "trigger.raid",
        ));
    }
    let (color, minimum) = mana_spent_at_least(condition)?;
    Some((
        TriggerConditionSpec::SourceManaSpentAtLeast { color, minimum },
        "mana.spent.condition",
        if labelled("Adamant — ") {
            "adamant.trigger"
        } else {
            "mana.spent.trigger"
        },
    ))
}

pub(super) fn mana_spent_at_least(
    condition: &Condition,
) -> Option<(Option<crate::ManaColor>, u32)> {
    use ir::Expr::Constant;
    let Condition::Compare {
        left:
            Expr::ManaSpent {
                object: ObjectRef::Source,
                filter:
                    ir::SpentManaFilter {
                        colors,
                        snow: false,
                    },
                aggregation,
            },
        test:
            ir::NumberTest::Compare {
                comparison: ir::Comparison::GreaterOrEqual,
                value: Constant(minimum),
            },
    } = condition
    else {
        return None;
    };
    let minimum = u32::try_from(*minimum).ok().filter(|count| *count > 0)?;
    let color = match (aggregation, colors.as_deref()) {
        (ir::SpentManaAggregation::MaximumPerColor, None) => None,
        (ir::SpentManaAggregation::Count, Some([color])) => {
            Some(super::color(color).filter(|color| *color != crate::ManaColor::Colorless)?)
        }
        _ => return None,
    };
    Some((color, minimum))
}

fn past_event(condition: &Condition, threshold: i64) -> Option<&EventSpec> {
    let Condition::Compare {
        left:
            Expr::EventHistory {
                event,
                window: ir::HistoryWindow::ThisTurn,
                measure: ir::HistoryMeasure::Occurrences,
            },
        test:
            ir::NumberTest::Compare {
                comparison: ir::Comparison::GreaterOrEqual,
                value: Constant(amount),
            },
    } = condition
    else {
        return None;
    };
    (*amount == threshold).then_some(event)
}

fn creature_died(condition: &Condition) -> bool {
    matches!(
        past_event(condition, 1),
        Some(EventSpec::ZoneChange {
            from: Some(EventZone::Battlefield),
            to: EventZone::Graveyard,
            objects: Filter::CardType(CardType::Creature),
        })
    )
}

fn celebrated(condition: &Condition) -> bool {
    let Some(EventSpec::ZoneChange {
        from: None,
        to: EventZone::Battlefield,
        objects: Filter::AllOf(filters),
    }) = past_event(condition, 2)
    else {
        return false;
    };
    matches!(filters.as_slice(), [Filter::Not(land), Filter::ControlledBy(One(AbilityController))]
        | [Filter::ControlledBy(One(AbilityController)), Filter::Not(land)] if matches!(land.as_ref(), Filter::CardType(CardType::Land)))
}

fn death_condition() -> TriggerConditionSpec {
    TriggerConditionSpec::All(vec![EffectCondition::CreaturesDiedThisTurn])
}

fn set_guard(ast: &mut AbilityAst, guard: TriggerConditionSpec) -> Option<()> {
    let AbilityAst::TriggeredEffects { trigger, .. } = ast else {
        return None;
    };
    trigger.intervening_condition = Some(guard);
    Some(())
}

fn entry(effect: EffectSpec) -> AbilityAst {
    compiler_triggers::enter_draw::source_entry_effects(vec![effect], Vec::new())
}

fn step(step: TriggerStep, effect: EffectSpec) -> AbilityAst {
    ability_spec::step_trigger_ast(
        step,
        TriggerControllerScope::SourceController,
        SourceTapCondition::Any,
        effect,
    )
}

fn draw(operation: &Operation) -> Option<EffectSpec> {
    let Operation::Draw {
        players: One(AbilityController),
        amount: Constant(count),
    } = operation
    else {
        return None;
    };
    Some(draw_effect(NumberExpr::Constant(i64::from(
        super::spell_program::bounded_count(*count)?,
    ))))
}

fn draw_effect(count: NumberExpr) -> EffectSpec {
    EffectSpec::Primitive(EffectPrimitive::Draw {
        count,
        recipient: EffectRecipient::AbilityController,
    })
}

fn gain_amount(operation: &Operation) -> Option<i64> {
    let Operation::GainLife {
        players: One(AbilityController),
        amount: Constant(amount),
    } = operation
    else {
        return None;
    };
    (*amount > 0).then_some(*amount)
}

fn life_change(amount: i64) -> EffectSpec {
    EffectSpec::TriggerPlayerChange {
        effect: TriggerEffect::GainLife {
            player: TriggerPlayer::AbilityController,
            amount,
        },
    }
}
