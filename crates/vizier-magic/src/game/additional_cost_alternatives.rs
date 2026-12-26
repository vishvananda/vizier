//! A cost with alternatives: the chosen object states which one is paid, and
//! no object states the alternative that takes none (CR 601.2b).
#![forbid(clippy::wildcard_enum_match_arm)]
use super::super::MagicEngine;
use super::super::in_flight::InFlightSubject;
use super::{AdditionalCostDefinition, keyword_action_blight, life, sacrifice};
use crate::state::{
    DiscardCause, LastKnownId, MagicEventKind, ObjectReference, StackChoices, ZoneKind,
    ZoneMoveReason,
};
use vizier_content_magic::{
    DiscardAlternative, NumberExpr, ObjectlessAlternative, PermanentAlternative,
};
use vizier_core::{ObjectId, PlayerId};

#[derive(Clone, Copy)]
struct Alternatives<'a> {
    permanent: Option<&'a PermanentAlternative>,
    discard: Option<&'a DiscardAlternative>,
    otherwise: Option<&'a ObjectlessAlternative>,
}

fn parts(cost: &AdditionalCostDefinition) -> Option<Alternatives<'_>> {
    let AdditionalCostDefinition::Alternatives {
        permanent,
        discard,
        otherwise,
    } = cost
    else {
        return None;
    };
    Some(Alternatives {
        permanent: permanent.as_ref(),
        discard: discard.as_ref(),
        otherwise: otherwise.as_ref(),
    })
}

fn in_hand(engine: &MagicEngine, player: PlayerId, object: ObjectId) -> bool {
    engine
        .state
        .active_object(object)
        .is_some_and(|card| card.location == engine.location(ZoneKind::Hand, Some(player)))
}

/// Whether this object pays the alternative of its zone.
pub(super) fn admits(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
    cost: &AdditionalCostDefinition,
    object: ObjectId,
) -> bool {
    let Some(parts) = parts(cost) else {
        return false;
    };
    if in_hand(engine, player, object) {
        return parts.discard.is_some_and(|discard| {
            super::chosen_discard::eligible(engine, player, subject, object)
                && discard.object.as_ref().is_none_or(|matching| {
                    engine.additional_cost_card_matches(player, subject, matching, object)
                })
        });
    }
    match parts.permanent {
        Some(PermanentAlternative::Sacrifice(predicate)) => {
            engine.sacrifice_cost_object_matches(player, subject, predicate, object)
                && !engine.selected_mana_activation_disposes(object)
        }
        Some(PermanentAlternative::Tap(predicate)) => {
            engine.tap_cost_object_matches(player, subject, predicate, object)
        }
        Some(PermanentAlternative::Blight(amount)) => {
            keyword_action_blight::matches(engine, player, *amount, object)
        }
        None => false,
    }
}

/// The printed slot holds one admitted object, or nothing when the other
/// alternative can be paid.
pub(super) fn satisfied(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
    cost: &AdditionalCostDefinition,
    choices: &StackChoices,
) -> bool {
    match choices.ordered_objects.as_slice() {
        [] => parts(cost).is_some_and(|parts| match parts.otherwise {
            Some(ObjectlessAlternative::Mana(_)) => true,
            Some(ObjectlessAlternative::Life(amount)) => life::satisfied(
                engine,
                player,
                subject,
                &NumberExpr::Constant(i64::from(*amount)),
                choices,
            ),
            None => false,
        }),
        [ObjectReference::Live(object)] => admits(engine, player, subject, cost, *object),
        _ => false,
    }
}

/// Pay the chosen alternative. The mana alternative is part of the spell's
/// mana cost, so it needs no payment here.
#[allow(
    clippy::too_many_arguments,
    reason = "Payment keeps the canonical planner's explicit inputs"
)]
pub(super) fn plan(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
    cost: &AdditionalCostDefinition,
    choices: &StackChoices,
    objects: &[ObjectReference],
    preceding_mutations: &[MagicEventKind],
    mutations: &mut Vec<MagicEventKind>,
    context: &mut sacrifice::PlanContext<'_>,
) -> Option<()> {
    let parts = parts(cost)?;
    let [reference] = objects else {
        if let Some(ObjectlessAlternative::Life(amount)) = parts.otherwise {
            mutations.extend(engine.printed_life_payment(
                player,
                subject,
                &NumberExpr::Constant(i64::from(*amount)),
                choices,
                preceding_mutations,
            )?);
        }
        return objects.is_empty().then_some(());
    };
    let ObjectReference::Live(object) = reference else {
        return None;
    };
    let object = *object;
    if !admits(engine, player, subject, cost, object) {
        return None;
    }
    let reason = if in_hand(engine, player, object) {
        ZoneMoveReason::Discard(DiscardCause::Cost)
    } else {
        match parts.permanent? {
            PermanentAlternative::Sacrifice(_) => ZoneMoveReason::Sacrifice,
            PermanentAlternative::Tap(_) => {
                return engine.append_tap_permanent_count_mutations(
                    player,
                    subject,
                    match parts.permanent? {
                        PermanentAlternative::Tap(predicate) => predicate,
                        PermanentAlternative::Sacrifice(_) | PermanentAlternative::Blight(_) => {
                            return None;
                        }
                    },
                    objects,
                    preceding_mutations,
                    mutations,
                );
            }
            PermanentAlternative::Blight(amount) => {
                return super::keyword_action_blight::plan(
                    engine, player, *amount, objects, mutations,
                );
            }
        }
    };
    let index = engine
        .state
        .last_known
        .len()
        .checked_add(context.preceding_zone_changes)?;
    context.requests.push(vec![
        engine
            .additional_cost_move(object, engine.owner(object)?)
            .with_reason(reason),
    ]);
    context.locked_choices.ordered_objects[0] =
        ObjectReference::LastKnown(LastKnownId::from_index(u32::try_from(index).ok()?));
    Some(())
}
