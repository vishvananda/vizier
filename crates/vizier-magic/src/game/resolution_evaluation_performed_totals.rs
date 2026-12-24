//! Running totals of what the committed events of this resolution did: the
//! damage dealt and the permanents that took it, the life lost and gained, the
//! cards drawn, the objects that entered the battlefield and those that were
//! put into a library or a hand. A committed event is past replacement and
//! prevention (rules 614.1a and 615.1). A program reads a total before and
//! after one instruction (rule 608.2c).
//!
//! Work: one pass over the events of each step.
#![forbid(clippy::wildcard_enum_match_arm)]

use crate::game::{EngineFault, MagicEngine};
use crate::state::{
    CardSubstrate, CommittedEvent, DamageRecipient, EvaluationValue, MagicEventKind,
    ObjectReference, ProgramEvaluation, ZoneKind,
};
use vizier_core::ObjectId;

pub(super) fn observe(
    engine: &MagicEngine,
    evaluation: &mut ProgramEvaluation,
    events: &[CommittedEvent],
) -> Result<(), EngineFault> {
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
    let mut entered = Vec::new();
    let mut damaged = Vec::new();
    for event in events {
        if let MagicEventKind::DamageDealt(dealt) = &event.kind {
            for recipient in dealt
                .assignments
                .iter()
                .flat_map(|assignment| &assignment.recipients)
            {
                let amount = match recipient {
                    DamageRecipient::Player { amount, .. } => amount.get(),
                    DamageRecipient::Object { object, amount } => {
                        damaged.push(ObjectReference::Live(*object));
                        amount.get()
                    }
                };
                damage = add(damage, amount)?;
            }
        } else if let MagicEventKind::LifeChanged { before, after, .. } = &event.kind {
            let change = add(after.get(), before.get().saturating_neg())?;
            if change < 0 {
                lost = add(lost, change.saturating_neg())?;
            } else {
                gained = add(gained, change)?;
            }
        } else if let MagicEventKind::CardsDrawn { cards, .. } = &event.kind {
            let count = i64::try_from(cards.transitions.len())
                .map_err(|_| EngineFault::ProgramEvaluation)?;
            drawn = add(drawn, count)?;
        } else if let MagicEventKind::ZoneChanged(batch) = &event.kind {
            for transition in &batch.transitions {
                for successor in &transition.successors {
                    let region = successor.object.location.region;
                    // A move within one zone does not put the card there.
                    if region == transition.from.location.region {
                        continue;
                    }
                    match kind(region) {
                        Some(ZoneKind::Library) => shelved = add(shelved, 1)?,
                        Some(ZoneKind::Hand) => held = add(held, 1)?,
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
        let amount = match capture.tag {
            vizier_rules::PERFORMED_DAMAGE_CAPTURE => damage,
            vizier_rules::PERFORMED_LIFE_LOSS_CAPTURE => lost,
            vizier_rules::PERFORMED_LIFE_GAIN_CAPTURE => gained,
            vizier_rules::PERFORMED_DRAWS_CAPTURE => drawn,
            vizier_rules::PERFORMED_LIBRARY_ARRIVALS_CAPTURE => shelved,
            vizier_rules::PERFORMED_HAND_ARRIVALS_CAPTURE => held,
            tag @ (vizier_rules::PERFORMED_ENTRIES_CAPTURE
            | vizier_rules::PERFORMED_DAMAGED_CAPTURE) => {
                let new = if tag == vizier_rules::PERFORMED_ENTRIES_CAPTURE {
                    &permanents
                } else {
                    &damaged
                };
                let entry = captures
                    .entry(capture.tag)
                    .or_insert(EvaluationValue::ObjectSet(Vec::new()));
                let EvaluationValue::ObjectSet(objects) = entry else {
                    return Err(EngineFault::ProgramEvaluation);
                };
                objects.extend(new.iter().cloned());
                if objects.len() > usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS) {
                    return Err(EngineFault::ProgramEvaluation);
                }
                continue;
            }
            _ => continue,
        };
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

fn add(left: i64, right: i64) -> Result<i64, EngineFault> {
    left.checked_add(right)
        .ok_or(EngineFault::ProgramEvaluation)
}
