//! Running totals of what the committed events of this resolution did: the
//! damage dealt and the permanents that took it, the life lost and gained, the
//! cards drawn, the objects that entered the battlefield and those that were
//! put into a library or a hand, and the objects that each zone change took
//! and put. A committed event is past replacement and
//! prevention (rules 614.1a and 615.1). A program reads a total before and
//! after one instruction (rule 608.2c).
//!
//! Work: one pass over the events of each step.
#![forbid(clippy::wildcard_enum_match_arm)]

use crate::game::{EngineFault, MagicEngine};
use crate::state::{
    CardSubstrate, CommittedEvent, DamageRecipient, EvaluationValue, MagicEventKind,
    ObjectReference, ObjectRole, ProgramEvaluation, StackChoices, TargetRef, ZoneKind,
};
use std::collections::BTreeMap;
use vizier_content_magic::StaticRestriction;
use vizier_core::{ObjectId, PlayerId};
use vizier_rules::{ProtectedPlayers, RegionKind};

pub(super) fn observe(
    engine: &MagicEngine,
    evaluation: &mut ProgramEvaluation,
    body: Option<BodyPlayer>,
    events: &[CommittedEvent],
) -> Result<(), EngineFault> {
    observe_waiting_draws(engine, evaluation, body, events)?;
    let program = engine
        .pack
        .catalog()
        .program(evaluation.program)
        .ok_or(EngineFault::AbilityProgram)?;
    if !program
        .captures
        .iter()
        .any(|capture| vizier_rules::performed_total_capture(capture.tag))
    {
        return Ok(());
    }
    let (mut damage, mut lost, mut gained, mut drawn) = (0_i64, 0_i64, 0_i64, 0_i64);
    let regions = &engine.active_game().regions;
    let kind = |region| regions.get(region).map(|region| region.kind);
    let (mut shelved, mut held) = (0_i64, 0_i64);
    let (mut counters, mut uncountered) = (0_i64, 0_i64);
    let mut entered = Vec::new();
    let mut damaged = Vec::new();
    let mut countered = Vec::new();
    let (mut struck, mut gainers) = (Vec::new(), Vec::new());
    // Each zone change, with the zone that it was from.
    let mut arrived = Vec::new();
    let mut departed = Vec::new();
    let mut cards = Vec::new();
    // Each departure, with a zone that it was to.
    let mut sent = Vec::new();
    for event in events {
        if let MagicEventKind::DamageDealt(dealt) = &event.kind {
            for recipient in dealt
                .assignments
                .iter()
                .flat_map(|assignment| &assignment.recipients)
            {
                let amount = match recipient {
                    DamageRecipient::Player { player, amount, .. } => {
                        struck.push(*player);
                        amount.get()
                    }
                    DamageRecipient::Object { object, amount } => {
                        damaged.push(ObjectReference::Live(*object));
                        amount.get()
                    }
                };
                damage = add(damage, amount)?;
            }
        } else if let MagicEventKind::ObjectCounterChanged {
            object,
            before,
            after,
            ..
        } = &event.kind
        {
            if after.get() > before.get() {
                counters = add(counters, add(after.get(), before.get().saturating_neg())?)?;
                countered.push(ObjectReference::Live(*object));
            } else {
                let taken = add(before.get(), after.get().saturating_neg())?;
                uncountered = add(uncountered, taken)?;
            }
        } else if let MagicEventKind::LifeChanged {
            player,
            before,
            after,
            ..
        } = &event.kind
        {
            let change = add(after.get(), before.get().saturating_neg())?;
            if change < 0 {
                lost = add(lost, change.saturating_neg())?;
            } else {
                if change > 0 {
                    gainers.push(*player);
                }
                gained = add(gained, change)?;
            }
        } else if let MagicEventKind::CardsDrawn { cards, .. } = &event.kind {
            let count = i64::try_from(cards.transitions.len())
                .map_err(|_| EngineFault::ProgramEvaluation)?;
            drawn = add(drawn, count)?;
        } else if let MagicEventKind::ZoneChanged(batch) = &event.kind {
            for transition in &batch.transitions {
                let mut left = false;
                let mut reached = Vec::new();
                let from = kind(transition.from.location.region);
                for successor in &transition.successors {
                    let region = successor.object.location.region;
                    // A move within one zone does not put the card there.
                    if region == transition.from.location.region {
                        continue;
                    }
                    left = true;
                    let to = kind(region);
                    if !reached.contains(&to) {
                        reached.push(to);
                    }
                    // A card in a library has no identity that an effect
                    // can follow (rule 401.2).
                    if kind(region) != Some(ZoneKind::Library) {
                        arrived.push((from, ObjectReference::Live(successor.object.id)));
                    }
                    match kind(region) {
                        Some(ZoneKind::Library) => shelved = add(shelved, 1)?,
                        Some(ZoneKind::Hand) => {
                            held = add(held, 1)?;
                            cards.push(ObjectReference::Live(successor.object.id));
                        }
                        Some(
                            ZoneKind::Battlefield
                            | ZoneKind::Graveyard
                            | ZoneKind::Stack
                            | ZoneKind::Exile
                            | ZoneKind::Command
                            | ZoneKind::Ante,
                        )
                        | None => {}
                    }
                }
                if left {
                    let was = ObjectReference::LastKnown(transition.last_known.id);
                    sent.extend(reached.into_iter().map(|to| (to, was.clone())));
                    departed.push((from, was));
                }
            }
            entered.extend(
                batch
                    .transitions
                    .iter()
                    .flat_map(|transition| &transition.successors)
                    .map(|successor| (successor.object.id, successor.object.location.region)),
            );
        } else if let MagicEventKind::ObjectCreated { object, .. } = &event.kind
            && matches!(
                object
                    .representation
                    .card_like()
                    .map(|card| &card.substrate),
                Some(CardSubstrate::Token { .. })
            )
        {
            entered.push((object.id, object.location.region));
        }
    }
    let permanents = entered
        .into_iter()
        .filter(|(_, region)| kind(*region) == Some(ZoneKind::Battlefield))
        .map(|(object, _): (ObjectId, _)| ObjectReference::Live(object))
        .collect::<Vec<_>>();
    let captures = &mut evaluation.continuation.state.captures;
    for capture in &program.captures {
        if vizier_rules::performed_move_capture(capture.tag) {
            if capture.tag >= vizier_rules::PERFORMED_DEPARTURES_TO_CAPTURE {
                let zone = move_zone(capture.tag, vizier_rules::PERFORMED_DEPARTURES_TO_CAPTURE);
                extend(captures, capture.tag, of_zone(&sent, zone))?;
                continue;
            }
            if capture.tag == vizier_rules::PERFORMED_HAND_CARDS_CAPTURE {
                extend(captures, capture.tag, cards.iter().cloned())?;
                continue;
            }
            let (moved, base) = match capture.tag {
                vizier_rules::PERFORMED_ARRIVALS_CAPTURE => (&arrived, None),
                vizier_rules::PERFORMED_DEPARTURES_CAPTURE => (&departed, None),
                tag if tag < vizier_rules::PERFORMED_DEPARTURES_FROM_CAPTURE => (
                    &arrived,
                    Some(vizier_rules::PERFORMED_ARRIVALS_FROM_CAPTURE),
                ),
                _ => (
                    &departed,
                    Some(vizier_rules::PERFORMED_DEPARTURES_FROM_CAPTURE),
                ),
            };
            let new = moved
                .iter()
                .filter(|(from, _)| base.is_none_or(|base| *from == move_zone(capture.tag, base)))
                .map(|(_, object)| object.clone());
            extend(captures, capture.tag, new)?;
            continue;
        }
        let amount = match capture.tag {
            vizier_rules::PERFORMED_DAMAGE_CAPTURE => damage,
            vizier_rules::PERFORMED_LIFE_LOSS_CAPTURE => lost,
            vizier_rules::PERFORMED_LIFE_GAIN_CAPTURE => gained,
            vizier_rules::PERFORMED_DRAWS_CAPTURE => drawn,
            vizier_rules::PERFORMED_LIBRARY_ARRIVALS_CAPTURE => shelved,
            vizier_rules::PERFORMED_HAND_ARRIVALS_CAPTURE => held,
            vizier_rules::PERFORMED_COUNTERS_PUT_CAPTURE => counters,
            vizier_rules::PERFORMED_COUNTERS_TAKEN_CAPTURE => uncountered,
            tag @ (vizier_rules::PERFORMED_ENTRIES_CAPTURE
            | vizier_rules::PERFORMED_DAMAGED_CAPTURE
            | vizier_rules::PERFORMED_COUNTERED_CAPTURE) => {
                let new = if tag == vizier_rules::PERFORMED_ENTRIES_CAPTURE {
                    &permanents
                } else if tag == vizier_rules::PERFORMED_DAMAGED_CAPTURE {
                    &damaged
                } else {
                    &countered
                };
                extend(captures, capture.tag, new.iter().cloned())?;
                continue;
            }
            vizier_rules::PERFORMED_DAMAGED_PLAYERS_CAPTURE => {
                name(captures, capture.tag, &struck)?;
                continue;
            }
            vizier_rules::PERFORMED_GAINERS_CAPTURE => {
                name(captures, capture.tag, &gainers)?;
                continue;
            }
            _ => continue,
        };
        // A total that nothing has added to is not recorded: a missing one
        // reads as zero, and the replay of a waiting question records none.
        if amount == 0 {
            continue;
        }
        let entry = captures
            .entry(capture.tag)
            .or_insert(EvaluationValue::Int(0));
        let EvaluationValue::Int(total) = entry else {
            return Err(EngineFault::ProgramEvaluation);
        };
        *total = add(*total, amount)?;
    }
    Ok(())
}

/// A body in place of a draw makes that draw, and the later draws of the
/// instruction. The cards that the drawing player draws there count for each
/// instruction that waits for the body (rules 608.2c, 614.6 and 614.11). The
/// player of such an instruction is its controller or a player that it
/// targets, or the player whose draw the body replaced (rule 614.6). A
/// program reads its total before and after one instruction, so a draw that a
/// body makes during another instruction is in no difference. Work: one pass
/// over the events for each waiting frame.
fn observe_waiting_draws(
    engine: &MagicEngine,
    evaluation: &mut ProgramEvaluation,
    body: Option<BodyPlayer>,
    events: &[CommittedEvent],
) -> Result<(), EngineFault> {
    let mut next = evaluation.caller.as_deref_mut();
    while let Some(frame) = next {
        let program = engine
            .pack
            .catalog()
            .program(frame.evaluation.program)
            .ok_or(EngineFault::AbilityProgram)?;
        let tag = vizier_rules::PERFORMED_DRAWS_CAPTURE;
        if program.captures.iter().any(|capture| capture.tag == tag) {
            let drawn = cards_drawn(engine, frame.object, body, events)?;
            if drawn != 0 {
                let entry = frame
                    .evaluation
                    .continuation
                    .state
                    .captures
                    .entry(tag)
                    .or_insert(EvaluationValue::Int(0));
                let EvaluationValue::Int(total) = entry else {
                    return Err(EngineFault::ProgramEvaluation);
                };
                *total = add(*total, drawn)?;
            }
        }
        next = frame.evaluation.caller.as_deref_mut();
    }
    Ok(())
}

/// The player of the body that resolves.
#[derive(Clone, Copy)]
pub(super) struct BodyPlayer {
    controller: PlayerId,
    /// The rule replaces the draws of opponents, such as "instead that player
    /// skips that draw and you draw a card".
    of_opponents: bool,
}

/// The controller of `object`, when it is the body of a replaced event. Linear
/// in the rules of its ability.
pub(super) fn body_player(engine: &MagicEngine, object: ObjectId) -> Option<BodyPlayer> {
    let query = engine.rules_query();
    let ObjectRole::StackAbility(body) = &query.object(object)?.role else {
        return None;
    };
    if !crate::game::event_body::resolves(query, object) {
        return None;
    }
    let ability = engine.pack.catalog().ability(body.definition)?;
    let of_opponents = engine
        .pack
        .ability_static_restrictions(ability)
        .any(|(_, restriction)| {
            matches!(restriction, StaticRestriction::DrawRule(rule)
                if rule.players == ProtectedPlayers::Opponents)
        });
    Some(BodyPlayer {
        controller: query.controller(object)?,
        of_opponents,
    })
}

/// The cards that count for `waiting`. The controller of a body of a rule for
/// its own draws is the player whose draw it replaced, so its cards count. A
/// card that a controller draws in place of an opponent is not one that the
/// player of the waiting instruction drew (rules 121.2 and 614.6). Another
/// card counts when the controller of `waiting`, or a player that it targets,
/// draws it.
fn cards_drawn(
    engine: &MagicEngine,
    waiting: ObjectId,
    body: Option<BodyPlayer>,
    events: &[CommittedEvent],
) -> Result<i64, EngineFault> {
    events.iter().try_fold(0, |drawn, event| {
        if let MagicEventKind::CardsDrawn { player, cards, .. } = &event.kind
            && body.filter(|body| body.controller == *player).map_or_else(
                || is_drawer(engine, waiting, *player),
                |body| !body.of_opponents,
            )
        {
            let count = i64::try_from(cards.transitions.len())
                .map_err(|_| EngineFault::ProgramEvaluation)?;
            add(drawn, count)
        } else {
            Ok(drawn)
        }
    })
}

fn is_drawer(engine: &MagicEngine, waiting: ObjectId, player: PlayerId) -> bool {
    let query = engine.rules_query();
    let targeted = |choices: &StackChoices| {
        choices
            .targets()
            .any(|target| *target == TargetRef::Player(player))
    };
    query.controller(waiting) == Some(player)
        || query.object(waiting).is_some_and(|object| {
            if let ObjectRole::Spell(spell) = &object.role {
                targeted(&spell.choices)
            } else if let ObjectRole::StackAbility(ability) = &object.role {
                targeted(&ability.choices)
            } else {
                false
            }
        })
}

fn extend(
    captures: &mut BTreeMap<u16, EvaluationValue>,
    tag: u16,
    new: impl Iterator<Item = ObjectReference>,
) -> Result<(), EngineFault> {
    let mut new = new.peekable();
    if new.peek().is_none() {
        return Ok(());
    }
    let entry = captures
        .entry(tag)
        .or_insert(EvaluationValue::ObjectSet(Vec::new()));
    let EvaluationValue::ObjectSet(objects) = entry else {
        return Err(EngineFault::ProgramEvaluation);
    };
    objects.extend(new);
    if objects.len() > usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS) {
        return Err(EngineFault::ProgramEvaluation);
    }
    Ok(())
}

/// Add the players that are not yet in the set of `tag`. The work is the new
/// players times the players of the game.
fn name(
    captures: &mut BTreeMap<u16, EvaluationValue>,
    tag: u16,
    new: &[PlayerId],
) -> Result<(), EngineFault> {
    let entry = captures
        .entry(tag)
        .or_insert(EvaluationValue::PlayerSet(Vec::new()));
    let EvaluationValue::PlayerSet(players) = entry else {
        return Err(EngineFault::ProgramEvaluation);
    };
    for player in new {
        if !players.contains(player) {
            players.push(*player);
        }
    }
    Ok(())
}

/// The zone of a tag of a set of one zone.
fn move_zone(tag: u16, base: u16) -> Option<ZoneKind> {
    vizier_rules::MOVE_ORIGINS
        .get(usize::from(tag.saturating_sub(base)))
        .copied()
        .and_then(origin_zone)
}

fn of_zone(
    moved: &[(Option<ZoneKind>, ObjectReference)],
    zone: Option<ZoneKind>,
) -> impl Iterator<Item = ObjectReference> {
    moved
        .iter()
        .filter(move |(moved, _)| *moved == zone)
        .map(|(_, object)| object.clone())
}

const fn origin_zone(origin: RegionKind) -> Option<ZoneKind> {
    match origin {
        RegionKind::Battlefield => Some(ZoneKind::Battlefield),
        RegionKind::Graveyard => Some(ZoneKind::Graveyard),
        RegionKind::Exile => Some(ZoneKind::Exile),
        RegionKind::Hand => Some(ZoneKind::Hand),
        RegionKind::Library => Some(ZoneKind::Library),
        RegionKind::Stack | RegionKind::Command | RegionKind::Ante => None,
    }
}

fn add(left: i64, right: i64) -> Result<i64, EngineFault> {
    left.checked_add(right)
        .ok_or(EngineFault::ProgramEvaluation)
}
