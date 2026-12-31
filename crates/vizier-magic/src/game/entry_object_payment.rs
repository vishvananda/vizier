//! As a permanent enters, place a counter on a controlled permanent or
//! pay an entry offer with objects: discard or reveal cards from hand,
//! behold, put exiled cards into their owners' graveyards, or return
//! permanents to their owners' hands (CR 614.1c, 614.12a). The payer names
//! the objects before the permanent enters, and they move with the entry.
#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::{BTreeMap, BTreeSet};

use vizier_content_magic::{CounterKind, EntryAct, EntryInput, EntryObjects};
use vizier_core::{CheckedI64, ObjectId, PlayerId};

use super::evaluator::{PredicateInput, predicate_holds};
use super::{EngineFault, MagicEngine};
use crate::state::{
    DiscardCause, ModeId, ObjectReference, ObjectRole, RegionPlacement, TypedValue,
    ZoneChangeRequest, ZoneKind, ZoneMoveReason,
};

/// The most objects a multiple-selection offer names: each is one bit of the recorded
/// number. Later objects, in object order, are not offered.
const MOST_CANDIDATES: usize = 62;

/// The mode that declines the offer. The objects follow it.
pub(super) const DECLINE: u32 = 1;

/// The player who pays, the entrant, and the cards that already change zones
/// in this event.
pub(super) type Payer<'a> = (PlayerId, ObjectId, &'a BTreeSet<ObjectId>);

/// The objects the payment can name, in object order. One test of the
/// predicate for each object of the zones that the act reads. A card that
/// already changes zones can be named only where it does not move.
pub(super) fn candidates(
    engine: &MagicEngine,
    (player, entrant, moved): Payer<'_>,
    objects: &EntryObjects,
) -> Vec<ObjectId> {
    let hand = || {
        engine
            .objects_in(engine.location(ZoneKind::Hand, Some(player)))
            .iter()
            .copied()
    };
    let inputs = objects
        .inputs
        .iter()
        .map(|input| match input {
            EntryInput::Controller => PredicateInput::Player(player),
            EntryInput::Subtype(name) => PredicateInput::SubtypeName(name),
        })
        .collect::<Vec<_>>();
    let query = engine.rules_query();
    let leaves = matches!(
        objects.act,
        EntryAct::Discard | EntryAct::ExiledToGraveyard | EntryAct::ReturnToHand
    );
    let controlled = || {
        engine
            .objects_in(engine.location(ZoneKind::Battlefield, None))
            .iter()
            .copied()
            .filter(|id| {
                matches!(
                    query.object(*id).map(|object| &object.role),
                    Some(ObjectRole::Permanent(permanent)) if !permanent.phased_out
                ) && query.current_controller(*id) == Ok(Some(player))
            })
    };
    let matches = |card: &ObjectId| {
        *card != entrant
            && !(leaves && moved.contains(card))
            && predicate_holds(
                &query,
                &ObjectReference::Live(*card),
                &objects.predicate,
                &inputs,
                &[],
            )
            .is_ok_and(|holds| holds)
    };
    let mut found = match objects.act {
        EntryAct::Discard | EntryAct::Reveal => hand().filter(matches).collect::<Vec<_>>(),
        EntryAct::Behold => controlled().chain(hand()).filter(matches).collect(),
        EntryAct::ReturnToHand | EntryAct::PutCounter(_) => controlled().filter(matches).collect(),
        EntryAct::ExiledToGraveyard => engine
            .objects_in(engine.location(ZoneKind::Exile, None))
            .iter()
            .copied()
            .filter(matches)
            .collect(),
    };
    found.sort_unstable();
    // Single compulsory choices record an ordinal, not a bit mask.
    if !matches!(objects.act, EntryAct::PutCounter(_)) {
        found.truncate(MOST_CANDIDATES);
    }
    found
}

/// Whether the offer can be taken with `options` candidates.
fn payable(objects: &EntryObjects, options: u32) -> bool {
    options > 0
        && objects
            .count
            .is_none_or(|count| options >= u32::from(count))
}

/// Whether the question is passed. A question about a hand stands whenever the
/// hand holds a card: whether it is asked must not tell what the hand holds.
pub(super) fn skips(engine: &MagicEngine, by: Payer<'_>, objects: &EntryObjects) -> bool {
    let (player, entrant, _) = by;
    let options = || u32::try_from(candidates(engine, by, objects).len()).unwrap_or(u32::MAX);
    let empty_hand = || {
        engine
            .objects_in(engine.location(ZoneKind::Hand, Some(player)))
            .iter()
            .all(|card| *card == entrant)
    };
    match objects.act {
        EntryAct::Discard | EntryAct::Reveal => empty_hand(),
        EntryAct::PutCounter(_) => options() == 0,
        EntryAct::Behold => empty_hand() && options() == 0,
        EntryAct::ExiledToGraveyard | EntryAct::ReturnToHand => !payable(objects, options()),
    }
}

/// How many objects a recorded number names, if the payment allows that many.
fn named(value: i64, count: Option<u8>) -> Option<u32> {
    let named = (value > 0).then(|| value.count_ones())?;
    count
        .is_none_or(|count| named == u32::from(count))
        .then_some(named)
}

/// Whether a recorded answer can be taken. A recipient root cannot read the
/// cards of a hidden hand, so it keeps the recorded one.
pub(super) fn admits(objects: &EntryObjects, options: u32, hidden: bool, value: i64) -> bool {
    if matches!(objects.act, EntryAct::PutCounter(_)) {
        return (1..=i64::from(options)).contains(&value);
    }
    named(value, objects.count).is_some()
        && ((hidden
            && matches!(
                objects.act,
                EntryAct::Discard | EntryAct::Reveal | EntryAct::Behold
            ))
            || (options < u64::BITS && value >> options == 0))
}

/// The smallest and largest number of modes, and the modes.
pub(super) fn modes(objects: &EntryObjects, options: u32) -> (u32, u32, Vec<ModeId>) {
    if matches!(objects.act, EntryAct::PutCounter(_)) {
        return (1, 1, (1..=options).map(ModeId).collect());
    }
    if !payable(objects, options) {
        return (1, 1, vec![ModeId(DECLINE)]);
    }
    (
        1,
        objects.count.map_or(options, u32::from),
        (DECLINE..=options.saturating_add(DECLINE))
            .map(ModeId)
            .collect(),
    )
}

/// The typed answer, or an outer `None` to refuse the command.
#[expect(
    clippy::option_option,
    reason = "the outer option refuses the command and the inner one declines the offer"
)]
pub(super) fn answer(
    objects: &EntryObjects,
    options: u32,
    modes: &[ModeId],
) -> Option<Option<TypedValue>> {
    if matches!(objects.act, EntryAct::PutCounter(_)) {
        let [mode] = modes else {
            return None;
        };
        let value = i64::from(mode.0);
        return admits(objects, options, false, value)
            .then_some(Some(TypedValue::Integer(CheckedI64::new(value))));
    }
    if matches!(modes, [mode] if mode.0 == DECLINE) {
        return Some(None);
    }
    let mut value = 0_i64;
    for mode in modes {
        let place = mode.0.checked_sub(DECLINE + 1)?;
        if place >= options || value & (1_i64 << place) != 0 {
            return None;
        }
        value |= 1_i64 << place;
    }
    named(value, objects.count)?;
    Some(Some(TypedValue::Integer(CheckedI64::new(value))))
}

/// The objects that the recorded number names.
fn picked(
    candidates: &[ObjectId],
    count: Option<u8>,
    value: i64,
) -> Result<Vec<ObjectId>, EngineFault> {
    named(value, count).ok_or(EngineFault::InvalidInFlightChoices)?;
    if candidates.len() < u64::BITS as usize && value >> candidates.len() != 0 {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    Ok(candidates
        .iter()
        .enumerate()
        .filter(|(place, _)| value & (1_i64 << place) != 0)
        .map(|(_, card)| *card)
        .collect())
}

/// Name each object for the payer. A face-down card keeps its name hidden.
pub(super) fn labels(
    engine: &MagicEngine,
    by: Payer<'_>,
    objects: &EntryObjects,
) -> BTreeMap<u32, String> {
    let (player, _, _) = by;
    let hand = engine.location(ZoneKind::Hand, Some(player));
    let name = |card: ObjectId| {
        let state = engine.state.objects().get(card)?;
        if state
            .representation
            .card_like()
            .is_some_and(|card| card.face.face_down.is_some())
        {
            return Some("a face-down card".to_owned());
        }
        // A token has no card face.
        let id = match engine.card_definition(card) {
            Some(definition) => engine.pack.default_face(definition)?.name,
            None => {
                engine
                    .rules_query()
                    .current_characteristics_shared(card)
                    .ok()?
                    .name
            }
        };
        let name = engine.pack.catalog().registries.card_names.get(id)?;
        Some(name.external_id.clone())
    };
    let verb = |card: ObjectId| match objects.act {
        EntryAct::PutCounter(_) => "Choose",
        EntryAct::Discard => "Discard",
        EntryAct::Reveal => "Reveal",
        EntryAct::Behold => {
            if engine
                .state
                .objects()
                .get(card)
                .is_some_and(|object| object.location == hand)
            {
                "Reveal"
            } else {
                "Choose"
            }
        }
        EntryAct::ExiledToGraveyard => "Move",
        EntryAct::ReturnToHand => "Return",
    };
    if let EntryAct::PutCounter(counter) = objects.act {
        return (1..)
            .zip(candidates(engine, by, objects))
            .filter_map(|(mode, card)| {
                let noun = counter.source_phrase();
                let name = name(card)?;
                let article = counter.source_article();
                Some((mode, format!("Put {article}{noun} on {name}")))
            })
            .collect();
    }
    std::iter::once((DECLINE, "Decline".to_owned()))
        .chain(
            (DECLINE + 1..)
                .zip(candidates(engine, by, objects))
                .filter_map(|(mode, card)| Some((mode, format!("{} {}", verb(card), name(card)?)))),
        )
        .collect()
}

/// What the accepted payments of one entrant name.
#[derive(Default)]
pub(super) struct ObjectPayments {
    pub discards: Vec<ObjectId>,
    pub unexiled: Vec<ObjectId>,
    pub returned: Vec<ObjectId>,
    pub placements: Vec<(ObjectId, CounterKind)>,
}

/// Pay with the recorded objects. Returns how many were named.
pub(super) fn take(
    engine: &MagicEngine,
    by: Payer<'_>,
    objects: &EntryObjects,
    value: i64,
    payments: &mut ObjectPayments,
    reveals: &mut Vec<ObjectId>,
) -> Result<u32, EngineFault> {
    let (player, _, _) = by;
    let candidates = candidates(engine, by, objects);
    if let EntryAct::PutCounter(counter) = objects.act {
        let card = usize::try_from(value)
            .ok()
            .and_then(|ordinal| ordinal.checked_sub(1))
            .and_then(|index| candidates.get(index))
            .ok_or(EngineFault::InvalidInFlightChoices)?;
        payments.placements.push((*card, counter));
        return Ok(1);
    }
    let picked = picked(&candidates, objects.count, value)?;
    let number = u32::try_from(picked.len()).map_err(|_| EngineFault::InvalidInFlightChoices)?;
    match objects.act {
        EntryAct::PutCounter(_) => return Err(EngineFault::InvalidInFlightChoices),
        EntryAct::Discard => payments.discards.extend(picked),
        EntryAct::Reveal => reveals.extend(picked),
        EntryAct::Behold => {
            // A chosen permanent stays; a chosen card is revealed.
            let hand = engine.location(ZoneKind::Hand, Some(player));
            reveals.extend(picked.into_iter().filter(|card| {
                engine
                    .state
                    .objects()
                    .get(*card)
                    .is_some_and(|object| object.location == hand)
            }));
        }
        EntryAct::ExiledToGraveyard => payments.unexiled.extend(picked),
        EntryAct::ReturnToHand => payments.returned.extend(picked),
    }
    Ok(number)
}

/// Put the counters on existing permanents before the entry commits. The
/// shared counter writer accumulates prior placements on the same object.
pub(super) fn place(
    engine: &MagicEngine,
    payments: &ObjectPayments,
    events: &mut Vec<crate::state::MagicEventKind>,
) -> Result<(), EngineFault> {
    for (object, counter) in &payments.placements {
        super::source_counter::change(
            engine.rules_query(),
            &ObjectReference::Live(*object),
            counter.runtime_tag(),
            1,
            events,
        )?;
    }
    Ok(())
}

/// The movements of the accepted payments, each into a zone of its owner.
pub(super) fn requests(
    engine: &MagicEngine,
    payments: &ObjectPayments,
) -> Result<Vec<ZoneChangeRequest>, EngineFault> {
    payments
        .discards
        .iter()
        .map(|card| (*card, ZoneKind::Graveyard, true))
        .chain(
            payments
                .unexiled
                .iter()
                .map(|card| (*card, ZoneKind::Graveyard, false)),
        )
        .chain(
            payments
                .returned
                .iter()
                .map(|card| (*card, ZoneKind::Hand, false)),
        )
        .map(|(card, zone, discard)| {
            let owner = engine.owner(card).ok_or(EngineFault::SpellOwner)?;
            let request = ZoneChangeRequest::move_to(
                card,
                engine.state.active_game_id(),
                engine.location(zone, Some(owner)),
                RegionPlacement::Top,
                ObjectRole::ZoneCard,
            );
            Ok(if discard {
                request.with_reason(ZoneMoveReason::Discard(DiscardCause::Cost))
            } else {
                request
            })
        })
        .collect()
}

#[cfg(test)]
mod placement_tests {
    use super::{CounterKind, EntryAct, EntryObjects, ModeId, admits, answer, modes};

    #[test]
    fn placement_requires_one_public_ordinal_including_beyond_mask_width() {
        let objects = EntryObjects {
            act: EntryAct::PutCounter(CounterKind::Phylactery),
            predicate: vizier_rules::ObjectPredicate::All(Vec::new()),
            inputs: Vec::new(),
            count: Some(1),
            otherwise_graveyard: false,
        };
        assert_eq!(modes(&objects, 1), (1, 1, vec![ModeId(1)]));
        assert_eq!(answer(&objects, 1, &[]), None);
        assert_eq!(answer(&objects, 2, &[ModeId(1), ModeId(2)]), None);
        assert_eq!(answer(&objects, 2, &[ModeId(3)]), None);
        assert!(!admits(&objects, 0, true, 1));
        assert!(!admits(&objects, 2, true, 3));
        assert!(!admits(&objects, 2, false, 0));
        assert!(answer(&objects, 64, &[ModeId(64)]).flatten().is_some());
    }
}
