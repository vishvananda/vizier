//! Counter triggers that depend on an observed player, attachment or event history.

use oracle_ir_grammar::model::{
    ir::{
        self, Condition, EventSpec, EventZone, Expr, ObjectEvent, ObjectFilter, ObjectRef,
        ObjectSet, Operation, PlayerRef, PlayerSet, Recipients, TurnPoint,
    },
    mtg_types::CardType,
};

use crate::{
    CounterKind, SourceTapCondition, TriggerControllerScope, TriggerStep, ability_spec,
    compiler_triggers,
};

use super::{Lowered, Source, aura::Host, counters, permanents, single_operation, unannounced};

#[path = "compiler_oracle_grammar_attachment_counters.rs"]
pub(super) mod attachment_counters;

pub(super) fn lower(
    event: &EventSpec,
    announcement: &ir::Announcement,
    operation: &Operation,
    aura: Option<Host>,
) -> Option<Lowered> {
    if !unannounced(announcement) {
        return None;
    }
    if let Some((kind, amount)) = counters::remove_source(operation) {
        return remove_source(event, kind, amount);
    }
    let Operation::PutCounters { placements } = operation else {
        return None;
    };
    let [
        ir::CounterPlacement {
            recipients,
            kind,
            amount,
            selection: None,
        },
    ] = placements.as_slice()
    else {
        return None;
    };
    match (recipients, amount) {
        (Recipients::Players(PlayerSet::One(player)), Expr::Constant(amount)) => {
            let amount = u32::try_from(*amount).ok().filter(|amount| *amount > 0)?;
            let kind = match kind {
                oracle_ir::counter::CounterKind::Named(
                    oracle_ir::counter::CounterName::PoisonCounter,
                ) => CounterKind::Poison,
                _ => permanents::counter(kind)?,
            };
            player_counter(event, player, kind, amount)
        }
        (Recipients::Objects(ObjectSet::One(ObjectRef::Source)), Expr::EventAmount)
            if controller_dealt_damage(event) =>
        {
            Some(
                crate::compiler_source_counters::counters_equal_to_controller_damage(
                    permanents::counter(kind)?,
                ),
            )
        }
        (Recipients::Objects(ObjectSet::One(ObjectRef::Source)), amount)
            if turn_history(amount).is_some_and(creature_death) =>
        {
            Some(
                crate::compiler_source_counters::count_creature_deaths_at_end_step(
                    end_step_scope(event)?,
                    permanents::counter(kind)?,
                ),
            )
        }
        (Recipients::Objects(ObjectSet::One(object)), Expr::Constant(1)) => {
            object_counter(event, object, permanents::counter(kind)?, aura)
        }
        _ => None,
    }
}

fn remove_source(
    event: &EventSpec,
    counter: CounterKind,
    amount: &ir::CounterAmount,
) -> Option<Lowered> {
    match (event, amount) {
        (
            EventSpec::Turn {
                point,
                players: PlayerSet::One(PlayerRef::AbilityController),
            },
            ir::CounterAmount::Count(ir::Count::Exactly(Expr::Constant(1))),
        ) => {
            let step = match point {
                TurnPoint::UpkeepBegins => TriggerStep::Upkeep,
                TurnPoint::DrawStepBegins => TriggerStep::Draw,
                _ => return None,
            };
            Some((
                ability_spec::step_trigger_ast(
                    step,
                    TriggerControllerScope::SourceController,
                    SourceTapCondition::Any,
                    counters::source_change(counter, -1),
                ),
                "trigger.step_remove_source_counter",
                "counter.change_source",
            ))
        }
        (EventSpec::State { condition }, ir::CounterAmount::All) => {
            let condition = super::conditions::lower(condition)?;
            if !matches!(condition, crate::EffectCondition::SourceCounterCountAtLeast { counter: kind, .. } if counter == kind)
            {
                return None;
            }
            Some((
                compiler_triggers::state::source_counter_clear(condition, counter),
                "trigger.state_source_counter_clear",
                "trigger.state_source_counter_clear",
            ))
        }
        _ => None,
    }
}

fn controller_dealt_damage(event: &EventSpec) -> bool {
    matches!(
        event,
        EventSpec::Damage(ir::DamageEvent {
            source_kind: ir::ObjectKind::Any,
            sources: ObjectFilter::Any,
            recipients: ir::DamageRecipients::Players(PlayerSet::One(PlayerRef::AbilityController)),
            grouping: ir::DamageGrouping::Recipient,
            subject: ir::DamageSubject::Recipient,
            kind: ir::DamageKind::Any,
        })
    )
}

pub(super) fn wind_counter_untap(objects: &ObjectFilter, body: &ir::Program) -> Option<Lowered> {
    let ObjectFilter::Counters {
        kind: Some(kind),
        comparison: ir::Comparison::Greater,
        value: Expr::Constant(0),
    } = objects
    else {
        return None;
    };
    if permanents::counter(kind) != Some(CounterKind::Wind) {
        return None;
    }
    let [
        ir::Instruction::Effect {
            operation:
                Operation::ModifyEvent {
                    change: ir::EventChange::Cancel,
                },
            ..
        },
        ir::Instruction::Effect {
            operation: Operation::RemoveCounters { removals },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let [
        ir::CounterRemoval {
            player: PlayerRef::AbilityController,
            recipients: Recipients::Objects(ObjectSet::One(ObjectRef::EventSubject)),
            kind: Some(removed),
            amount: ir::CounterAmount::All,
            selection: None,
        },
    ] = removals.as_slice()
    else {
        return None;
    };
    (permanents::counter(removed) == Some(CounterKind::Wind))
        .then(crate::compiler_static_replacement::wind_counter_untap)
}

fn player_counter(
    event: &EventSpec,
    player: &PlayerRef,
    kind: CounterKind,
    amount: u32,
) -> Option<Lowered> {
    match (event, player) {
        (
            EventSpec::Object {
                event: ObjectEvent::AttacksAndIsNotBlocked,
                objects: ObjectFilter::SameObject(ObjectRef::Source),
            },
            PlayerRef::DefendingPlayerOf(attacker),
        ) if kind == CounterKind::Poison && matches!(attacker.as_ref(), ObjectRef::Source) => {
            Some(compiler_triggers::unblocked_poison::defending_player_poison(amount))
        }
        (
            EventSpec::Damage(ir::DamageEvent {
                source_kind: ir::ObjectKind::Permanent,
                sources: ObjectFilter::SameObject(ObjectRef::Source),
                recipients: ir::DamageRecipients::Players(PlayerSet::All),
                grouping: ir::DamageGrouping::SourceRecipient,
                subject: ir::DamageSubject::Source,
                kind: damage_kind,
            }),
            PlayerRef::EventSubject,
        ) => {
            let combat = match damage_kind {
                ir::DamageKind::Any => false,
                ir::DamageKind::Combat => true,
                _ => return None,
            };
            Some((
                compiler_triggers::source_damage_player_counter(combat, kind, amount),
                "trigger.source_damages_player_counter",
                "trigger.source_damages_player_counter",
            ))
        }
        _ => None,
    }
}

fn object_counter(
    event: &EventSpec,
    object: &ObjectRef,
    kind: CounterKind,
    aura: Option<Host>,
) -> Option<Lowered> {
    match (event, object) {
        (
            EventSpec::Player {
                event: ir::PlayerEvent::Sacrifices,
                players: PlayerSet::One(PlayerRef::AbilityController),
                objects: Some(ObjectFilter::CardType(card_type)),
            },
            ObjectRef::Source,
        ) if matches!(
            kind,
            CounterKind::PlusOnePlusOne | CounterKind::PlusTwoPlusTwo
        ) =>
        {
            let permanent_type = super::target_move::permanent_type(card_type)?;
            let mut ast = compiler_triggers::source_entry_trigger_ast(
                None,
                Some(crate::TargetSpecPredicate::PermanentTypes(vec![
                    permanent_type,
                ])),
                vec![counters::effect(kind, 1, crate::EffectRecipient::Source)],
            );
            let crate::AbilityAst::TriggeredEffects { trigger, .. } = &mut ast else {
                return None;
            };
            trigger.from_zone = Some(crate::AbilityZone::Battlefield);
            trigger.to_zone = None;
            trigger.zone_change_reason = crate::ZoneChangeReasonFilter::Sacrifice;
            trigger.controller_scope = TriggerControllerScope::SourceController;
            trigger.subject = crate::TriggerSubject::Any;
            Some((
                ast,
                "trigger.controller_sacrifice_source_counter",
                "trigger.controller_sacrifice_source_counter",
            ))
        }
        (
            EventSpec::Turn {
                point: TurnPoint::UpkeepBegins,
                players: PlayerSet::One(PlayerRef::ControllerOf(host)),
            },
            ObjectRef::EventSubject,
        ) if aura.is_some_and(Host::creature) && attached_to_source(host) => {
            compiler_triggers::attached_upkeep::upkeep_counter(kind)
        }
        (
            EventSpec::Object {
                event: ObjectEvent::BecomesTapped,
                objects: ObjectFilter::SameObject(host),
            },
            ObjectRef::EventSubject,
        ) if kind == CounterKind::MinusZeroMinusTwo
            && aura.is_some_and(Host::creature)
            && attached_to_source(host) =>
        {
            Some((
                ability_spec::attached_permanent_tap_put_counter(kind, 1),
                "trigger.attached_creature_tap_minus_zero_minus_two_counter",
                "trigger.attached_tap_minus_zero_minus_two_counter",
            ))
        }
        (
            EventSpec::Object {
                event: ObjectEvent::BecomesTapped,
                objects: ObjectFilter::Any,
            },
            ObjectRef::EventSubject,
        ) if kind == CounterKind::Wind => Some((
            ability_spec::permanent_tap_put_counter(kind, 1),
            "trigger.permanent_becomes_tapped_put_wind_counter",
            "trigger.permanent_tap_wind_counter",
        )),
        (event, host)
            if super::is_source_entry(event)
                && aura.is_some_and(Host::creature)
                && super::attached_effects::resolution_host(host) =>
        {
            Some(compiler_triggers::entry_attached_counter::put_on_attachment(kind))
        }
        _ => None,
    }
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
    if let Some(lowered) = combat_participation_removal(event, condition, body) {
        return Some(lowered);
    }
    let scope = end_step_scope(event)?;
    let (ObjectSet::One(ObjectRef::Source), kind, amount) =
        counters::placement(single_operation(body)?)?
    else {
        return None;
    };
    if amount == 1 && history_at_least_one(condition).is_some_and(creature_death) {
        return crate::compiler_source_counters_death_condition::any_creature_died(
            scope,
            kind,
            source.label == Some("Morbid"),
        );
    }
    if kind == CounterKind::PlusOnePlusOne
        && amount == 1
        && scope == TriggerControllerScope::Any
        && source_damaged_opponent(condition)
    {
        return Some(compiler_triggers::end_step::opponent_damage_counter());
    }
    if void_history(condition) {
        let ast = ability_spec::step_trigger_ast(
            TriggerStep::End,
            scope,
            SourceTapCondition::Any,
            counters::source_change(kind, amount),
        );
        let word = source
            .clause
            .is_some_and(|clause| clause.starts_with("Void — "));
        return crate::compiler_void::bind_trigger(ast, word);
    }
    None
}

fn combat_participation_removal(
    event: &EventSpec,
    condition: &Condition,
    body: &ir::Program,
) -> Option<Lowered> {
    let EventSpec::Turn {
        point: TurnPoint::CombatEnds,
        players,
    } = event
    else {
        return None;
    };
    let scope = turn_scope(players)?;
    let Condition::ObjectMatches {
        object: ObjectRef::Source,
        filter: ObjectFilter::AnyOf(filters),
    } = condition
    else {
        return None;
    };
    let [first, second] = filters.as_slice() else {
        return None;
    };
    if !matches!(
        (combat_occurrence(first)?, combat_occurrence(second)?),
        (ObjectEvent::Attacks, ObjectEvent::Blocks) | (ObjectEvent::Blocks, ObjectEvent::Attacks)
    ) {
        return None;
    }
    let (counter, ir::CounterAmount::Count(ir::Count::Exactly(Expr::Constant(1)))) =
        counters::remove_source(single_operation(body)?)?
    else {
        return None;
    };
    Some(crate::compiler_source_counters::combat_participation_removal(scope, counter))
}

fn combat_occurrence(filter: &ObjectFilter) -> Option<&ObjectEvent> {
    let ObjectFilter::Condition(condition) = filter else {
        return None;
    };
    combat_event_occurrence(condition)
}

pub(super) fn combat_event_occurrence(condition: &Condition) -> Option<&ObjectEvent> {
    let Condition::Compare {
        left:
            Expr::EventHistory {
                event,
                window: ir::HistoryWindow::ThisCombat,
                measure: ir::HistoryMeasure::Occurrences,
            },
        test:
            ir::NumberTest::Compare {
                comparison: ir::Comparison::GreaterOrEqual,
                value: Expr::Constant(1),
            },
    } = condition
    else {
        return None;
    };
    let EventSpec::Object {
        event,
        objects: ObjectFilter::SameObject(ObjectRef::Candidate),
    } = event.as_ref()
    else {
        return None;
    };
    Some(event)
}

fn end_step_scope(event: &EventSpec) -> Option<TriggerControllerScope> {
    let EventSpec::Turn {
        point: TurnPoint::EndStepBegins,
        players,
    } = event
    else {
        return None;
    };
    turn_scope(players)
}

fn turn_scope(players: &PlayerSet) -> Option<TriggerControllerScope> {
    match players {
        PlayerSet::All => Some(TriggerControllerScope::Any),
        PlayerSet::One(PlayerRef::AbilityController) => {
            Some(TriggerControllerScope::SourceController)
        }
        _ => None,
    }
}

fn turn_history(expr: &Expr) -> Option<&EventSpec> {
    let Expr::EventHistory {
        event,
        window: ir::HistoryWindow::ThisTurn,
        measure: ir::HistoryMeasure::Occurrences,
    } = expr
    else {
        return None;
    };
    Some(event.as_ref())
}

fn history_at_least_one(condition: &Condition) -> Option<&EventSpec> {
    let Condition::Compare {
        left,
        test:
            ir::NumberTest::Compare {
                comparison: ir::Comparison::GreaterOrEqual,
                value: Expr::Constant(1),
            },
    } = condition
    else {
        return None;
    };
    turn_history(left)
}

fn creature_death(event: &EventSpec) -> bool {
    matches!(
        event,
        EventSpec::ZoneChange {
            from: Some(EventZone::Battlefield),
            to: EventZone::Graveyard,
            objects: ObjectFilter::CardType(CardType::Creature),
        }
    )
}

fn source_damaged_opponent(condition: &Condition) -> bool {
    let Condition::ObjectMatches {
        object: ObjectRef::Source,
        filter: ObjectFilter::Condition(history),
    } = condition
    else {
        return false;
    };
    matches!(
        history_at_least_one(history),
        Some(EventSpec::Damage(ir::DamageEvent {
            source_kind: ir::ObjectKind::Permanent,
            sources: ObjectFilter::SameObject(ObjectRef::Candidate),
            recipients: ir::DamageRecipients::Players(PlayerSet::OpponentsOf(
                PlayerRef::AbilityController
            )),
            grouping: ir::DamageGrouping::SourceRecipient,
            subject: ir::DamageSubject::Source,
            kind: ir::DamageKind::Any,
        }))
    )
}

pub(super) fn void_history(condition: &Condition) -> bool {
    let Condition::AnyOf(conditions) = condition else {
        return false;
    };
    let [first, second] = conditions.as_slice() else {
        return false;
    };
    let leaves = |condition| {
        matches!(history_at_least_one(condition), Some(EventSpec::Object {
        event: ObjectEvent::LeavesBattlefield,
        objects: ObjectFilter::Not(filter),
    }) if matches!(filter.as_ref(), ObjectFilter::CardType(CardType::Land)))
    };
    let warped = |condition| {
        matches!(
            history_at_least_one(condition),
            Some(EventSpec::Spell {
                event: ir::SpellEvent::Cast,
                players: PlayerSet::All,
                spells: ObjectFilter::State(ir::ObjectState::Warped),
            })
        )
    };
    (leaves(first) && warped(second)) || (leaves(second) && warped(first))
}

fn attached_to_source(object: &ObjectRef) -> bool {
    matches!(object, ObjectRef::AttachedTo(source) if matches!(source.as_ref(), ObjectRef::Source))
}
