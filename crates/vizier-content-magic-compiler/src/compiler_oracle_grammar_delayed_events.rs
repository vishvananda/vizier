//! Delayed trigger forms that use Vizier's existing captured schedule programs.

use oracle_ir_grammar::model::{
    ir,
    mtg_types::{CardType, SubType},
};

use crate::compiler_triggers::{
    color_predicate, combat_relation_delayed_destroy, creature_excluding_black,
    enchanted_combat_delayed_destroy, source_attacks_or_blocks_schedule_sacrifice_damage,
    source_dies_schedule_token,
};
use crate::{PermanentType, TargetSpecControllerRelation, TargetSpecPredicate, TriggerSubject};

use super::{Lowered, aura, color, counters, single_operation, tokens, zone_triggers};

pub(super) fn lower(
    parent: &ir::EventSpec,
    operation: &ir::Operation,
    aura_host: Option<aura::Host>,
) -> Option<Lowered> {
    if let Some(lowered) = damage_delayed_life_loss(parent, operation) {
        return Some(lowered);
    }
    let ir::Operation::CreateDelayedTrigger {
        event,
        start: ir::DelayedStart::Immediately,
        expires: None,
        intervening_if: None,
        body,
    } = operation
    else {
        return None;
    };
    match event.as_ref() {
        ir::EventSpec::Turn {
            players: ir::PlayerSet::All,
            point: ir::TurnPoint::CombatEnds,
        } => block_pair_destroy(parent, body, aura_host)
            .or_else(|| source_combat_sacrifice(parent, body))
            .or_else(|| source_sacrifice_damage(parent, body)),
        ir::EventSpec::Turn {
            players: ir::PlayerSet::All,
            point: ir::TurnPoint::EndStepBegins,
        } if zone_triggers::is_source_death(parent) => Some(source_dies_schedule_token(
            tokens::one_defined_creature(single_operation(body)?)?,
        )),
        _ => None,
    }
}

fn damage_delayed_life_loss(event: &ir::EventSpec, operation: &ir::Operation) -> Option<Lowered> {
    use ir::{EventSpec, Expr, ObjectFilter, ObjectRef, Operand, Operation, PlayerRef, PlayerSet};

    if !matches!(
        event,
        EventSpec::Damage(ir::DamageEvent {
            kind: ir::DamageKind::Any,
            source_kind: ir::ObjectKind::Permanent,
            sources: ObjectFilter::SameObject(ObjectRef::Source),
            recipients: ir::DamageRecipients::Players(PlayerSet::All),
            subject: ir::DamageSubject::Source,
            grouping: ir::DamageGrouping::SourceRecipient,
        })
    ) {
        return None;
    }
    let Operation::DelayedUnlessPaid {
        event: trigger,
        body,
        payer: PlayerRef::EventSubject,
        mana,
    } = operation
    else {
        return None;
    };
    let Operand::Term {
        family,
        form,
        operands,
    } = trigger.as_ref()
    else {
        return None;
    };
    if family != "FutureTrigger"
        || form != "AtTheBeginningOfPlayersNextDrawStep"
        || !matches!(
            operands.as_slice(),
            [Operand::Player(PlayerRef::EventSubject)]
        )
    {
        return None;
    }
    let Operand::Program(payload) = body.as_ref() else {
        return None;
    };
    let Operation::LoseLife {
        players: PlayerSet::One(PlayerRef::EventSubject),
        amount: Expr::Constant(amount),
    } = single_operation(payload)?
    else {
        return None;
    };
    let Operand::List(mana) = mana.as_ref() else {
        return None;
    };
    let [
        Operand::Term {
            family,
            form,
            operands,
        },
    ] = mana.as_slice()
    else {
        return None;
    };
    let [Operand::Integer(cost)] = operands.as_slice() else {
        return None;
    };
    if family != "ManaSymbol" || form != "ManaCostGeneric" {
        return None;
    }
    let amount = i64::from(super::spell_program::bounded_count(*amount)?);
    let cost = u32::from(super::spell_program::bounded_count(*cost)?);
    Some((
        crate::compiler_triggers::delayed::life_loss_unless_paid(
            amount,
            vizier_rules::ScheduleBoundaryKind::controller(vizier_rules::ScheduleStep::Draw),
            cost,
        ),
        "trigger.source_damages_player_schedules_life_loss_unless_paid",
        "turn.schedule_cancellable_effect",
    ))
}

pub(super) fn next_end_step(operation: &ir::Operation) -> Option<&ir::Program> {
    let (point, body) = turn_step_payload(operation)?;
    matches!(point, ir::TurnPoint::EndStepBegins).then_some(body)
}

pub(super) fn spell_combat_history(
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    registered_turn_nonattacker_destruction(announcement, body)
        .or_else(|| targeted_combat_history(announcement, body))
}

fn registered_turn_nonattacker_destruction(
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    use ir::{
        EffectSubjects, EventZone, Instruction, ObjectFilter, ObjectKind, ObjectSet, Operation,
        PlayerRef, PlayerSet, ZoneScope,
    };
    if !super::unannounced(announcement) {
        return None;
    }
    let [
        Instruction::Effect {
            operation:
                Operation::CreateContinuousEffect {
                    affected:
                        EffectSubjects::Objects(ObjectSet::Zone {
                            kind: ObjectKind::Permanent,
                            scope: ZoneScope::Shared(EventZone::Battlefield),
                            filter: ObjectFilter::AllOf(eligible),
                        }),
                    changes,
                    duration: ir::Duration::EndOfTurn,
                    evaluation: ir::EffectEvaluation::LiveObjects,
                    source: ir::ObjectRef::Source,
                },
            ..
        },
        Instruction::Effect {
            operation:
                Operation::CreateDelayedTrigger {
                    event,
                    start: ir::DelayedStart::Immediately,
                    expires: None,
                    intervening_if: None,
                    body: delayed,
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if !matches!(
        eligible.as_slice(),
        [
            ObjectFilter::CardType(CardType::Creature),
            ObjectFilter::ControlledBy(PlayerSet::One(PlayerRef::Active)),
        ]
    ) || !matches!(
        changes.as_slice(),
        [ir::Change::Rule(ir::RuleChange::RequireCombat {
            action: ir::ObjectAction::Attack(ir::AttackDefenders::Any),
            amount: ir::RequirementAmount::Each,
        })]
    ) || !matches!(
        event.as_ref(),
        ir::EventSpec::Turn {
            players: PlayerSet::All,
            point: ir::TurnPoint::EndStepBegins,
        }
    ) {
        return None;
    }
    let Operation::Destroy {
        objects:
            ObjectSet::Zone {
                kind: ObjectKind::Permanent,
                scope: ZoneScope::Shared(EventZone::Battlefield),
                filter: ObjectFilter::AllOf(victims),
            },
        regeneration: true,
    } = single_operation(delayed)?
    else {
        return None;
    };
    let [
        ObjectFilter::CardType(CardType::Creature),
        ObjectFilter::Not(subtype),
        ObjectFilter::ControlledBy(PlayerSet::One(controller)),
        ObjectFilter::Not(attacked),
        ObjectFilter::ControlledContinuouslySince { player, since },
    ] = victims.as_slice()
    else {
        return None;
    };
    if !matches!(subtype.as_ref(), ObjectFilter::Subtype(SubType::Wall))
        || !registered_active_player(controller)
        || !registered_active_player(player)
        || !matches!(attacked.as_ref(), ObjectFilter::History {
            event: ir::ObjectHistory::Attacked,
            window: ir::ObjectWindow::TurnOf(moment),
        } if matches!(moment.as_ref(), ir::Moment::DelayedRegistration))
        || !matches!(since, ir::Moment::StartOfTurnContaining(moment)
            if matches!(moment.as_ref(), ir::Moment::DelayedRegistration))
    {
        return None;
    }
    Some((
        crate::compiler_attack_requirement::mass_attack_requirement(),
        "spell.ordered_effects",
        "effects.ordered",
    ))
}

fn registered_active_player(player: &ir::PlayerRef) -> bool {
    matches!(player, ir::PlayerRef::AsOf { moment, player }
        if matches!(moment.as_ref(), ir::Moment::DelayedRegistration)
            && matches!(player.as_ref(), ir::PlayerRef::Active))
}

fn targeted_combat_history(announcement: &ir::Announcement, body: &ir::Program) -> Option<Lowered> {
    use ir::{EventSpec, EventZone, ObjectFilter, ObjectKind, ObjectSet, Operation, PlayerSet};

    if !super::creature_permanent(super::single_target(announcement)?) {
        return None;
    }
    let Operation::CreateDelayedTrigger {
        event,
        start: ir::DelayedStart::Immediately,
        expires: Some(ir::Duration::EndOfTurn),
        intervening_if: None,
        body,
    } = single_operation(body)?
    else {
        return None;
    };
    if !matches!(
        event.as_ref(),
        EventSpec::Turn {
            players: PlayerSet::All,
            point: ir::TurnPoint::CombatEnds,
        }
    ) {
        return None;
    }
    let Operation::Destroy {
        objects:
            ObjectSet::Zone {
                kind: ObjectKind::Permanent,
                scope: ir::ZoneScope::Shared(EventZone::Battlefield),
                filter: ObjectFilter::AllOf(filters),
            },
        regeneration: true,
    } = single_operation(body)?
    else {
        return None;
    };
    let ([
        ObjectFilter::CardType(CardType::Creature),
        ObjectFilter::AnyOf(pairs),
    ]
    | [
        ObjectFilter::AnyOf(pairs),
        ObjectFilter::CardType(CardType::Creature),
    ]) = filters.as_slice()
    else {
        return None;
    };
    let [first, second] = pairs.as_slice() else {
        return None;
    };
    let first = target_block_history(first)?;
    let second = target_block_history(second)?;
    matches!(
        (first, second),
        (ir::PairEvent::Blocks, ir::PairEvent::BecomesBlockedBy)
            | (ir::PairEvent::BecomesBlockedBy, ir::PairEvent::Blocks)
    )
    .then(crate::compiler_schedule::targeted_combat_history_destroy)
}

fn target_block_history(filter: &ir::ObjectFilter) -> Option<ir::PairEvent> {
    use ir::{Condition, EventSpec, Expr, ObjectFilter, ObjectRef};

    let ObjectFilter::Condition(history) = filter else {
        return None;
    };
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
                value: Expr::Constant(1),
            },
    } = history.as_ref()
    else {
        return None;
    };
    let EventSpec::Pair {
        event,
        objects: ObjectFilter::SameObject(ObjectRef::Candidate),
        others:
            ObjectFilter::SameObject(ObjectRef::Target {
                slot: ir::TargetSlot(0),
                index: 0,
            }),
    } = event.as_ref()
    else {
        return None;
    };
    Some(*event)
}

pub(super) fn turn_step_payload(
    operation: &ir::Operation,
) -> Option<(&ir::TurnPoint, &ir::Program)> {
    let (point, players, body) = turn_step_program(operation)?;
    matches!(players, ir::PlayerSet::All).then_some((point, body))
}

pub(super) fn turn_step_program(
    operation: &ir::Operation,
) -> Option<(&ir::TurnPoint, &ir::PlayerSet, &ir::Program)> {
    let ir::Operation::CreateDelayedTrigger {
        event,
        start: ir::DelayedStart::Immediately,
        expires: None,
        intervening_if: None,
        body,
    } = operation
    else {
        return None;
    };
    let ir::EventSpec::Turn { players, point } = event.as_ref() else {
        return None;
    };
    Some((point, players, body))
}

fn block_pair_destroy(
    parent: &ir::EventSpec,
    body: &ir::Program,
    aura_host: Option<aura::Host>,
) -> Option<Lowered> {
    let (subject, filter) = block_observation(parent, aura_host)?;
    // This observation selects the catalog schedule with the counter followup.
    if subject == TriggerSubject::AttachedObject
        && matches!(
            filter,
            TargetSpecPredicate::CreatureToughnessAtMost { maximum: 3, .. }
        )
    {
        return destroy_then_counter(body);
    }
    let ir::Operation::Destroy {
        objects: ir::ObjectSet::One(ir::ObjectRef::BlockPair(role)),
        regeneration: true,
    } = single_operation(body)?
    else {
        return None;
    };
    matches!(
        (subject, role),
        (_, ir::BlockRole::Other)
            | (TriggerSubject::CombatAttacker, ir::BlockRole::Blocker)
            | (TriggerSubject::CombatBlocker, ir::BlockRole::Attacker)
    )
    .then(|| combat_relation_delayed_destroy(subject, filter))
}

fn block_observation(
    parent: &ir::EventSpec,
    aura_host: Option<aura::Host>,
) -> Option<(TriggerSubject, TargetSpecPredicate)> {
    match parent {
        ir::EventSpec::AnyOf(events) => {
            let [left, right] = events.as_slice() else {
                return None;
            };
            let (left_subject, left_filter, left_blocks) = block_pair(left)?;
            let (right_subject, right_filter, right_blocks) = block_pair(right)?;
            if left_subject != right_subject
                || left_filter != right_filter
                || left_blocks == right_blocks
            {
                return None;
            }
            let subject = if left_subject {
                aura_host?
                    .creature()
                    .then_some(TriggerSubject::AttachedObject)?
            } else {
                TriggerSubject::Any
            };
            Some((subject, left_filter))
        }
        event => {
            let (attached, filter, blocks) = block_pair(event)?;
            if attached {
                return None;
            }
            let subject = if blocks {
                TriggerSubject::CombatBlocker
            } else {
                TriggerSubject::CombatAttacker
            };
            Some((subject, filter))
        }
    }
}

fn destroy_then_counter(body: &ir::Program) -> Option<Lowered> {
    use ir::{Condition, Expr, Instruction, ObjectRef, ObjectSet, Operation, PlayerSet};

    let [
        Instruction::Effect {
            operation:
                Operation::Destroy {
                    objects: ObjectSet::One(ObjectRef::BlockPair(ir::BlockRole::Other)),
                    regeneration: true,
                },
            result: destroyed,
        },
        Instruction::If {
            condition:
                Condition::Compare {
                    left: Expr::CountObjects(objects),
                    test:
                        ir::NumberTest::Compare {
                            comparison: ir::Comparison::Greater,
                            value: Expr::Constant(0),
                        },
                },
            then,
            otherwise,
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if !otherwise.instructions.is_empty()
        || !matches!(objects.as_ref(), ObjectSet::Transition { result, phase: ir::ObjectPhase::After }
            if result.0 == destroyed.0)
    {
        return None;
    }
    let Operation::CreateDelayedTrigger {
        event,
        start: ir::DelayedStart::Immediately,
        expires: None,
        intervening_if: None,
        body,
    } = single_operation(then)?
    else {
        return None;
    };
    if !matches!(
        event.as_ref(),
        ir::EventSpec::Turn {
            players: PlayerSet::All,
            point: ir::TurnPoint::EndStepBegins,
        }
    ) {
        return None;
    }
    matches!(
        counters::placement(single_operation(body)?)?,
        (
            ObjectSet::One(ObjectRef::EventSubject),
            crate::CounterKind::PlusOnePlusOne,
            1
        )
    )
    .then(enchanted_combat_delayed_destroy)
}

fn block_pair(event: &ir::EventSpec) -> Option<(bool, TargetSpecPredicate, bool)> {
    let ir::EventSpec::Pair {
        event,
        objects: ir::ObjectFilter::SameObject(subject),
        others,
    } = event
    else {
        return None;
    };
    let blocks = match event {
        ir::PairEvent::Blocks => true,
        ir::PairEvent::BecomesBlockedBy => false,
        _ => return None,
    };
    let attached = match subject {
        ir::ObjectRef::Source => false,
        ir::ObjectRef::AttachedTo(object) if matches!(object.as_ref(), ir::ObjectRef::Source) => {
            true
        }
        _ => return None,
    };
    Some((attached, counterpart(others)?, blocks))
}

fn counterpart(filter: &ir::ObjectFilter) -> Option<TargetSpecPredicate> {
    use TargetSpecPredicate as Predicate;
    use ir::ObjectFilter::{AllOf, AnyOf, CardType as Type, Color, Not, Property, Subtype};

    match filter {
        Type(CardType::Creature) => Some(Predicate::PermanentTypes(vec![PermanentType::Creature])),
        Subtype(SubType::Wall) => Some(Predicate::PermanentSubtype("Wall".to_owned())),
        AllOf(filters) => {
            let ([Type(CardType::Creature), qualifier] | [qualifier, Type(CardType::Creature)]) =
                filters.as_slice()
            else {
                return None;
            };
            match qualifier {
                Not(excluded) => match excluded.as_ref() {
                    Subtype(SubType::Wall) => {
                        Some(Predicate::PermanentWithoutSubtype("Wall".to_owned()))
                    }
                    Color(ir::ManaColor::Black) => Some(creature_excluding_black()),
                    _ => None,
                },
                Color(value) => Some(color_predicate(vec![color(value)?])),
                AnyOf(colors) if colors.len() > 1 => {
                    let colors = colors
                        .iter()
                        .map(|filter| match filter {
                            Color(value) => color(value),
                            _ => None,
                        })
                        .collect::<Option<Vec<_>>>()?;
                    Some(color_predicate(colors))
                }
                Property {
                    property: ir::Property::Toughness,
                    test:
                        ir::NumberTest::Compare {
                            comparison: ir::Comparison::LessOrEqual,
                            value: ir::Expr::Constant(maximum),
                        },
                } if *maximum > 0 => Some(Predicate::CreatureToughnessAtMost {
                    maximum: *maximum,
                    controller: TargetSpecControllerRelation::Any,
                }),
                _ => None,
            }
        }
        _ => None,
    }
}

fn source_combat_sacrifice(parent: &ir::EventSpec, body: &ir::Program) -> Option<Lowered> {
    use crate::TriggerEventKind::{AttackersDeclared, BecomesBlocking};
    use ir::{EventSpec, ObjectEvent, ObjectRef, ObjectSet, Operation, PlayerRef, PlayerSet};

    if !matches!(
        single_operation(body)?,
        Operation::Sacrifice {
            objects: ObjectSet::One(ObjectRef::EventSubject | ObjectRef::Source),
            players: PlayerSet::One(PlayerRef::AbilityController),
            choose: None,
        }
    ) {
        return None;
    }
    let (event, additional) = match parent {
        EventSpec::AnyOf(events) => {
            let [first, second] = events.as_slice() else {
                return None;
            };
            match (source_object_event(first)?, source_object_event(second)?) {
                (ObjectEvent::Attacks, ObjectEvent::Blocks)
                | (ObjectEvent::Blocks, ObjectEvent::Attacks) => {
                    (AttackersDeclared, vec![BecomesBlocking])
                }
                _ => return None,
            }
        }
        event => match source_object_event(event)? {
            ObjectEvent::Attacks => (AttackersDeclared, Vec::new()),
            ObjectEvent::Blocks => (BecomesBlocking, Vec::new()),
            _ => return None,
        },
    };
    Some((
        crate::compiler_triggers::source_combat_schedule_sacrifice(event, additional),
        "trigger.source_combat_schedule_sacrifice",
        "trigger.source_combat_schedule_sacrifice",
    ))
}

fn source_object_event(event: &ir::EventSpec) -> Option<ir::ObjectEvent> {
    match event {
        ir::EventSpec::Object {
            event,
            objects: ir::ObjectFilter::SameObject(ir::ObjectRef::Source),
        } => Some(*event),
        _ => None,
    }
}

fn source_sacrifice_damage(parent: &ir::EventSpec, body: &ir::Program) -> Option<Lowered> {
    use ir::{
        EventSpec, Instruction::Effect, ObjectEvent, ObjectRef, ObjectSet, Operation,
        PlayerRef::AbilityController, PlayerSet,
    };

    let EventSpec::AnyOf(events) = parent else {
        return None;
    };
    let [first, second] = events.as_slice() else {
        return None;
    };
    if !matches!(
        (source_object_event(first)?, source_object_event(second)?),
        (ObjectEvent::Attacks, ObjectEvent::Blocks) | (ObjectEvent::Blocks, ObjectEvent::Attacks)
    ) {
        return None;
    }
    let [
        Effect {
            operation:
                Operation::Sacrifice {
                    objects: ObjectSet::One(ObjectRef::EventSubject),
                    players: PlayerSet::One(AbilityController),
                    choose: None,
                },
            ..
        },
        Effect {
            operation:
                Operation::DealDamage {
                    source: ObjectRef::EventSubject,
                    amount: ir::Expr::Constant(amount),
                    recipients: ir::Recipients::Players(PlayerSet::One(AbilityController)),
                    preventable: true,
                    rider: None,
                    additional: additional_damage,
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if !additional_damage.is_empty() {
        return None;
    }
    (*amount > 0).then(|| source_attacks_or_blocks_schedule_sacrifice_damage(*amount))
}
