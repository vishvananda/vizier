//! Death-triggered returns keyed to the exact graveyard and battlefield arrivals.

use oracle_ir_grammar::model::{ir, mtg_types::CardType};

use super::super::{
    Lowered, Source, activation, aura, delayed_events, graveyard_triggers::move_event_destination,
    single_operation, tokens, unannounced,
};
use ir::{
    BattlefieldState, Condition, EntryController, EventSpec, EventZone, Expr, Instruction,
    MovementDestination, ObjectFilter, ObjectRef, ObjectSet, Operation, PlayerRef, PlayerSet,
    ResultId,
};

pub(super) fn death(
    event: &EventSpec,
    announcement: &ir::Announcement,
    body: &ir::Program,
    aura_host: Option<aura::Host>,
    source: Source<'_>,
) -> Option<Lowered> {
    let EventSpec::ZoneChange {
        objects,
        from: Some(EventZone::Battlefield),
        to: EventZone::Graveyard,
    } = event
    else {
        return None;
    };
    if !unannounced(announcement) {
        return None;
    }
    if aura_host.is_some_and(aura::Host::creature)
        && matches!(objects, ObjectFilter::SameObject(ObjectRef::AttachedTo(source))
            if matches!(source.as_ref(), ObjectRef::Source))
    {
        return host_and_aura(body).or_else(|| return_aura_and_token(body, source));
    }
    if damaged_creature(objects) {
        let at_end_step = delayed_events::next_end_step(single_operation(body)?)?;
        return after_source_damage(at_end_step);
    }
    None
}

fn return_aura_and_token(body: &ir::Program, source: Source<'_>) -> Option<Lowered> {
    let [
        Instruction::Effect {
            operation:
                Operation::Move {
                    objects: ObjectSet::One(ObjectRef::AuraAfterEnchantedLeft { aura, host }),
                    destination: MovementDestination::OwnersHand(arrival),
                    qualifiers,
                },
            ..
        },
        Instruction::Effect {
            operation: create, ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if !matches!(aura.as_ref(), ObjectRef::Source)
        || !matches!(host.as_ref(), ObjectRef::EventSubject)
        || !arrival.counters.is_empty()
        || !arrival.states.is_empty()
        || !qualifiers.is_empty()
    {
        return None;
    }
    let (crate::EffectSpec::CreateToken { token, .. }, tokens::Recipe::Creature, 1) =
        tokens::creation(create, source.clause)?
    else {
        return None;
    };
    Some(crate::compiler_triggers::attached_return_token::return_aura_and_create_token(token))
}

fn host_and_aura(body: &ir::Program) -> Option<Lowered> {
    let [
        Instruction::Effect {
            result: movement,
            operation: return_host,
        },
        Instruction::Effect {
            operation: delayed, ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let MovementDestination::Battlefield {
        controller: EntryController::Owner,
        arrival,
    } = move_event_destination(return_host, &EventZone::Graveyard)?
    else {
        return None;
    };
    if arrival.tapped
        || arrival.controller.is_some()
        || !arrival.counters.is_empty()
        || !arrival.states.is_empty()
    {
        return None;
    }
    let Operation::Move {
        objects: ObjectSet::One(ObjectRef::AuraAfterEnchantedLeft { aura, host }),
        destination:
            MovementDestination::Battlefield {
                controller: EntryController::Player(PlayerRef::AbilityController),
                arrival,
            },
        qualifiers,
    } = single_operation(delayed_events::next_end_step(delayed)?)?
    else {
        return None;
    };
    if !qualifiers.is_empty()
        || arrival.tapped
        || arrival.controller.is_some()
        || !arrival.counters.is_empty()
        || !matches!(aura.as_ref(), ObjectRef::Source)
        || !matches!(host.as_ref(), ObjectRef::EventSubject)
        || !matches!(arrival.states.as_slice(), [BattlefieldState::AttachedTo(object)]
            if singular_successor(object, movement))
    {
        return None;
    }
    Some(crate::compiler_triggers::attached_creature_death_return::delayed_aura_return())
}

fn after_source_damage(body: &ir::Program) -> Option<Lowered> {
    let [
        Instruction::Effect {
            result: movement,
            operation: reanimate,
        },
        Instruction::Effect {
            operation: control_loss,
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if !activation::returned_to_battlefield(move_event_destination(
        reanimate,
        &EventZone::Graveyard,
    )?) {
        return None;
    }
    matches!(single_operation(control_loss_payload(control_loss)?)?, Operation::Sacrifice {
        players: PlayerSet::One(PlayerRef::AbilityController), objects: ObjectSet::One(object),
        choose: None,
    } if singular_successor(object, movement))
    .then(crate::compiler_triggers::damaged_creature_death_reanimation)
}

pub(super) fn end_step_from_history(
    event: &EventSpec,
    condition: &Condition,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    if !unannounced(announcement)
        || !matches!(
            event,
            EventSpec::Turn {
                point: ir::TurnPoint::EndStepBegins,
                players: PlayerSet::All,
            }
        )
    {
        return None;
    }
    let Condition::Compare {
        left:
            Expr::EventHistory {
                event,
                measure: ir::HistoryMeasure::Occurrences,
                window: ir::HistoryWindow::ThisTurn,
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
    if !death_event(event) {
        return None;
    }
    let [
        Instruction::Effect {
            result: movement,
            operation:
                Operation::Move {
                    objects:
                        ObjectSet::FromHistoryDestinations {
                            event,
                            window: ir::HistoryWindow::ThisTurn,
                        },
                    destination,
                    qualifiers,
                },
        },
        Instruction::Effect {
            operation: delayed, ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if !death_event(event)
        || !qualifiers.is_empty()
        || !activation::returned_to_battlefield(destination)
    {
        return None;
    }
    matches!(single_operation(control_loss_payload(delayed)?)?, Operation::Sacrifice {
        players: PlayerSet::One(PlayerRef::AbilityController),
        objects: ObjectSet::Transition { result, phase: ir::ObjectPhase::After },
        choose: None,
    } if result.0 == movement.0)
    .then(crate::compiler_triggers::damage_history::end_step_damage_history_return)
}

fn death_event(event: &EventSpec) -> bool {
    matches!(event, EventSpec::ZoneChange {
        objects, from: Some(EventZone::Battlefield), to: EventZone::Graveyard,
    } if damaged_creature(objects))
}

fn control_loss_payload(operation: &Operation) -> Option<&ir::Program> {
    let Operation::CreateDelayedTrigger {
        event,
        start: ir::DelayedStart::Immediately,
        expires: None,
        intervening_if: None,
        body,
    } = operation
    else {
        return None;
    };
    matches!(
        event.as_ref(),
        EventSpec::Player {
            event: ir::PlayerEvent::LosesControl,
            objects: Some(ObjectFilter::SameObject(ObjectRef::Source)),
            players: PlayerSet::One(PlayerRef::AbilityController),
        }
    )
    .then_some(body)
}

fn singular_successor(object: &ObjectRef, movement: &ResultId) -> bool {
    matches!(object, ObjectRef::Result { result, index: 0, phase: ir::ObjectPhase::After }
        if result.0 == movement.0)
}

fn damaged_creature(objects: &ObjectFilter) -> bool {
    let ObjectFilter::AllOf(filters) = objects else {
        return false;
    };
    let [first, second] = filters.as_slice() else {
        return false;
    };
    let creature =
        |filter: &ObjectFilter| matches!(filter, ObjectFilter::CardType(CardType::Creature));
    (creature(first) && source_damage_history(second))
        || (creature(second) && source_damage_history(first))
}

fn source_damage_history(filter: &ObjectFilter) -> bool {
    let ObjectFilter::Condition(history) = filter else {
        return false;
    };
    let Condition::Compare {
        left:
            Expr::EventHistory {
                event,
                measure: ir::HistoryMeasure::Occurrences,
                window: ir::HistoryWindow::ThisTurn,
            },
        test:
            ir::NumberTest::Compare {
                comparison: ir::Comparison::GreaterOrEqual,
                value: Expr::Constant(1),
            },
    } = history.as_ref()
    else {
        return false;
    };
    matches!(
        event.as_ref(),
        EventSpec::Damage(ir::DamageEvent {
            grouping: ir::DamageGrouping::SourceRecipient,
            kind: ir::DamageKind::Any,
            recipients: ir::DamageRecipients::Objects(ObjectFilter::SameObject(
                ObjectRef::Candidate
            )),
            source_kind: ir::ObjectKind::Permanent,
            sources: ObjectFilter::SameObject(ObjectRef::Source),
            subject: ir::DamageSubject::Recipient,
        })
    )
}
