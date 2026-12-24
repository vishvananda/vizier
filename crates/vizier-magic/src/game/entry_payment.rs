//! The offers a permanent makes as it enters, and the entry changes that read
//! the answers (CR 614.1c, 614.12a). The entry value continuation asks before
//! the permanent enters, and the entry commit runs the entry program once.
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_content_magic::{
    AbilityDefId, CounterKind, EntryChange, EntryInput, EntryQuestion, EntryTest,
};
use vizier_core::{CheckedI64, ObjectId, PlayerId};

use super::evaluator::{PredicateInput, predicate_holds};
use super::{EngineFault, MagicEngine};
use crate::cardpack::{EntryPayment, EntryValueChoice};
use crate::state::{
    CHOSEN_INTEGER_DESIGNATION, CardObservation, CardSubstrate, DesignationOccurrenceId,
    DesignationState, Duration, MagicEventKind, MagicState, ModeId, ObjectReference, ObjectRole,
    RuleTag, RulesSource, TypedValue, ZoneChangeRequest, ZoneDestination, ZoneKind,
};

/// Marks which card the controller chose to reveal until the entry commits.
const ENTRY_REVEAL_RULE: RuleTag = RuleTag(614_121);

/// What the settled entry programs of one entering permanent change.
#[derive(Default)]
pub(super) struct Settlement {
    pub tapped: bool,
    pub counters: Vec<(CounterKind, u32)>,
    pub life: i64,
    pub reveals: Vec<ObjectId>,
}

/// One predicate test for each card in the payer's hand, in object order.
fn revealable(
    engine: &MagicEngine,
    player: PlayerId,
    entrant: ObjectId,
    subtypes: [Option<vizier_content_magic::SubtypeId>; 2],
) -> Vec<ObjectId> {
    let query = engine.rules_query();
    let mut cards = engine
        .objects_in(engine.location(ZoneKind::Hand, Some(player)))
        .iter()
        .copied()
        .filter(|card| {
            *card != entrant
                && query
                    .current_characteristics_shared(*card)
                    .is_ok_and(|current| {
                        subtypes
                            .iter()
                            .flatten()
                            .any(|subtype| current.type_line.subtypes.contains(subtype))
                    })
        })
        .collect::<Vec<_>>();
    cards.sort_unstable();
    cards
}

/// A recipient root hides another player's hand, so it cannot decide that no
/// card in that hand matches.
fn hand_is_hidden(engine: &MagicEngine, player: PlayerId) -> bool {
    engine
        .objects_in(engine.location(ZoneKind::Hand, Some(player)))
        .iter()
        .any(|card| {
            engine
                .state
                .objects()
                .get(*card)
                .and_then(|object| object.representation.card_like())
                .is_some_and(|card| matches!(card.substrate, CardSubstrate::Opaque { .. }))
        })
}

/// The number of ways to take the offer. `reserved_life` is what the player
/// already agreed to pay for permanents that enter at the same time.
pub(super) fn options(
    engine: &MagicEngine,
    player: PlayerId,
    entrant: ObjectId,
    payment: EntryPayment,
    reserved_life: i64,
) -> u32 {
    match payment {
        EntryPayment::Life(amount) => {
            let total =
                u64::from(amount).saturating_add(u64::try_from(reserved_life).unwrap_or(u64::MAX));
            u32::from(super::life_paid_mana::can_pay_life(engine, player, total))
        }
        EntryPayment::Reveal(subtypes) => {
            u32::try_from(revealable(engine, player, entrant, subtypes).len()).unwrap_or(u32::MAX)
        }
    }
}

/// Whether the continuation passes this declaration without a question: there
/// is no opponent to choose, the life cannot be paid (CR 118.3), or the hand
/// is empty. A reveal is asked whenever the hand holds a card, even when none
/// matches and only declining is possible: whether a question stands must not
/// tell other players what the hand holds.
pub(super) fn skips(
    engine: &MagicEngine,
    player: PlayerId,
    entrant: ObjectId,
    choice: EntryValueChoice,
    reserved_life: i64,
) -> bool {
    match choice {
        EntryValueChoice::Payment(payment @ EntryPayment::Life(_)) => {
            options(engine, player, entrant, payment, reserved_life) == 0
        }
        EntryValueChoice::Payment(EntryPayment::Reveal(_)) => engine
            .objects_in(engine.location(ZoneKind::Hand, Some(player)))
            .iter()
            .all(|card| *card == entrant),
        // The question is listed only while an object can be copied.
        EntryValueChoice::CopySource => false,
        EntryValueChoice::Value(_) | EntryValueChoice::DifferentBasicLandType => {
            choice.kind() == Some(vizier_content_magic::EntryValueKind::Opponent)
                && super::entry_values::opponents(engine, player).is_empty()
        }
    }
}

/// A movement that builds its own entry event never asks and never settles, so
/// it refuses a card that has an entry program. A fault is better than a wrong
/// permanent.
pub(super) fn refuse_unasked_request(
    pack: &crate::CardPack,
    state: &MagicState,
    request: &ZoneChangeRequest,
) -> Result<(), EngineFault> {
    if asks_on_entry(pack, state, request) {
        return Err(EngineFault::UnsupportedSpellProgram);
    }
    Ok(())
}

/// Whether the move enters a card that has an entry program or an entry copy.
pub(super) fn asks_on_entry(
    pack: &crate::CardPack,
    state: &MagicState,
    request: &ZoneChangeRequest,
) -> bool {
    let enters = matches!(
        &request.destination,
        ZoneDestination::Move { role, .. } if matches!(**role, ObjectRole::Permanent(_))
    );
    if !enters {
        return false;
    }
    let definition = state.objects().get(request.object).and_then(|object| {
        let card = object.representation.card_like()?;
        card.card_definition()
    });
    // An entry program or an entry copy asks before the permanent enters.
    definition.is_some_and(|definition| {
        let abilities = pack
            .iter_abilities(definition)
            .map(|ability| ability.id)
            .collect::<Vec<_>>();
        !pack.entry_programs(&abilities).is_empty()
            || abilities
                .iter()
                .any(|&ability| pack.copy_entry(ability).is_some())
    })
}

/// Whether a recorded answer is one of the offer's options. A recipient root
/// cannot count the cards of a hidden hand, so it keeps the recorded one.
pub(super) fn admits(
    engine: &MagicEngine,
    player: PlayerId,
    entrant: ObjectId,
    payment: EntryPayment,
    reserved_life: i64,
    ordinal: i64,
) -> bool {
    let options = options(engine, player, entrant, payment, reserved_life);
    u32::try_from(ordinal).is_ok_and(|ordinal| {
        ordinal > 0
            && (ordinal <= options
                || match payment {
                    EntryPayment::Life(_) => false,
                    EntryPayment::Reveal(_) => hand_is_hidden(engine, player),
                })
    })
}

/// Declining is a mode of its own, so that a question stands even when the
/// offer cannot be taken. The ways to take it follow.
const DECLINE: u32 = 1;

/// The modes of an offer that can be taken in `options` ways.
pub(super) fn modes(options: u32) -> Vec<ModeId> {
    (DECLINE..=options.saturating_add(DECLINE))
        .map(ModeId)
        .collect()
}

/// The typed answer to an offer, or an outer `None` to refuse the command.
#[expect(
    clippy::option_option,
    reason = "the outer option refuses the command and the inner one declines the offer"
)]
pub(super) fn answer(
    engine: &MagicEngine,
    player: PlayerId,
    entrant: ObjectId,
    payment: EntryPayment,
    reserved_life: i64,
    modes: &[ModeId],
) -> Option<Option<TypedValue>> {
    let [mode] = modes else {
        return None;
    };
    if mode.0 == DECLINE {
        return Some(None);
    }
    let ordinal = mode.0.checked_sub(DECLINE)?;
    (1..=options(engine, player, entrant, payment, reserved_life))
        .contains(&ordinal)
        .then(|| Some(TypedValue::Integer(CheckedI64::new(i64::from(ordinal)))))
}

/// Name each way to take the offer, for the payer only.
pub(super) fn labels(
    engine: &MagicEngine,
    player: PlayerId,
    entrant: ObjectId,
    payment: EntryPayment,
) -> std::collections::BTreeMap<u32, String> {
    let ways: Vec<(u32, String)> = match payment {
        EntryPayment::Life(amount) => vec![(1, format!("Pay {amount} life"))],
        EntryPayment::Reveal(subtypes) => (1_u32..)
            .zip(revealable(engine, player, entrant, subtypes))
            .filter_map(|(ordinal, card)| {
                let face = engine.pack.default_face(engine.card_definition(card)?)?;
                let name = engine.pack.catalog().registries.card_names.get(face.name)?;
                Some((ordinal, format!("Reveal {}", name.external_id)))
            })
            .collect(),
    };
    std::iter::once((DECLINE, "Decline".to_owned()))
        .chain(
            ways.into_iter()
                .map(|(ordinal, label)| (ordinal.saturating_add(DECLINE), label)),
        )
        .collect()
}

/// The record of an accepted offer, carried to the entry commit. The caller
/// assigns its occurrence identity.
pub(super) fn accepted(
    engine: &MagicEngine,
    payment: EntryPayment,
    slot: u16,
    value: TypedValue,
) -> DesignationState {
    match payment {
        EntryPayment::Life(amount) => {
            super::entry_life_payment::designation(engine, slot, CheckedI64::new(i64::from(amount)))
        }
        EntryPayment::Reveal(_) => DesignationState {
            id: DesignationOccurrenceId(engine.state.next_transaction.0),
            kind: CHOSEN_INTEGER_DESIGNATION,
            slot,
            value,
            source: RulesSource::Rule(ENTRY_REVEAL_RULE),
            created_at: engine.state.next_timestamp,
            duration: Duration::Permanent,
        },
    }
}

fn records(designation: &DesignationState, payment: EntryPayment) -> bool {
    match payment {
        EntryPayment::Life(_) => super::entry_life_payment::paid(designation).is_some(),
        EntryPayment::Reveal(_) => {
            designation.kind == CHOSEN_INTEGER_DESIGNATION
                && designation.source == RulesSource::Rule(ENTRY_REVEAL_RULE)
        }
    }
}

/// Run the entry programs of one entering permanent with the recorded answers,
/// consuming the records. An offer without a record was declined or could not
/// be taken. One pass over the programs; a state condition visits each
/// permanent on the battlefield once.
pub(super) fn settle(
    engine: &MagicEngine,
    player: PlayerId,
    entrant: ObjectId,
    abilities: &[AbilityDefId],
    designations: &mut Vec<DesignationState>,
) -> Result<Settlement, EngineFault> {
    let mut settlement = Settlement::default();
    // Offers share one slot numbering across the programs, as their records do.
    let mut slot = 0_u16;
    for program in engine.pack.entry_programs(abilities) {
        let mut paid = Vec::new();
        for question in &program.questions {
            let cost = match question {
                EntryQuestion::Offer(cost) => cost,
                EntryQuestion::Choice(_) => continue,
            };
            let payment = engine.pack.entry_payment(cost);
            let record = designations
                .iter()
                .position(|record| record.slot == slot && records(record, payment));
            paid.push(record.is_some());
            if let Some(index) = record {
                let record = designations.remove(index);
                take(engine, player, entrant, payment, &record, &mut settlement)?;
            }
            slot = slot
                .checked_add(1)
                .ok_or(EngineFault::InvalidInFlightChoices)?;
        }
        change(engine, player, &program.changes, &paid, &mut settlement)?;
    }
    Ok(settlement)
}

/// The cost of an accepted offer.
fn take(
    engine: &MagicEngine,
    player: PlayerId,
    entrant: ObjectId,
    payment: EntryPayment,
    record: &DesignationState,
    settlement: &mut Settlement,
) -> Result<(), EngineFault> {
    let TypedValue::Integer(value) = record.value else {
        return Err(EngineFault::InvalidInFlightChoices);
    };
    match payment {
        EntryPayment::Life(_) => {
            settlement.life = settlement.life.saturating_add(value.get());
        }
        EntryPayment::Reveal(subtypes) => {
            let card = usize::try_from(value.get())
                .ok()
                .and_then(|ordinal| ordinal.checked_sub(1))
                .and_then(|index| {
                    revealable(engine, player, entrant, subtypes)
                        .get(index)
                        .copied()
                })
                .ok_or(EngineFault::InvalidInFlightChoices)?;
            settlement.reveals.push(card);
        }
    }
    Ok(())
}

fn change(
    engine: &MagicEngine,
    player: PlayerId,
    changes: &[EntryChange],
    paid: &[bool],
    settlement: &mut Settlement,
) -> Result<(), EngineFault> {
    for entry in changes {
        match entry {
            EntryChange::Tapped => settlement.tapped = true,
            EntryChange::Counters { counter, count } => {
                settlement.counters.push((*counter, *count));
            }
            EntryChange::If {
                test,
                then,
                otherwise,
            } => {
                let taken = if holds(engine, player, test, paid)? {
                    then
                } else {
                    otherwise
                };
                change(engine, player, taken, paid, settlement)?;
            }
        }
    }
    Ok(())
}

/// A state condition reads the game before the permanent enters (CR 614.12).
fn holds(
    engine: &MagicEngine,
    player: PlayerId,
    test: &EntryTest,
    paid: &[bool],
) -> Result<bool, EngineFault> {
    match test {
        EntryTest::Paid(offer) => paid
            .get(*offer)
            .copied()
            .ok_or(EngineFault::InvalidInFlightChoices),
        EntryTest::Permanents {
            predicate,
            inputs,
            comparison,
            count,
        } => {
            let inputs = inputs
                .iter()
                .map(|input| match input {
                    EntryInput::Controller => PredicateInput::Player(player),
                    EntryInput::Subtype(name) => PredicateInput::SubtypeName(name),
                })
                .collect::<Vec<_>>();
            let query = engine.rules_query();
            let mut matching = 0_i64;
            for object in engine.objects_in(engine.location(ZoneKind::Battlefield, None)) {
                let present = matches!(
                    query.object(*object).map(|object| &object.role),
                    Some(ObjectRole::Permanent(permanent)) if !permanent.phased_out
                );
                if present
                    && predicate_holds(
                        &query,
                        &ObjectReference::Live(*object),
                        predicate,
                        &inputs,
                        &[],
                    )
                    .map_err(|_| EngineFault::ProgramEvaluation)?
                {
                    matching = matching.saturating_add(1);
                }
            }
            Ok(comparison.holds(matching, *count))
        }
    }
}

/// Put the tapped state and the counters of a settlement on the entrant.
pub(super) fn apply(
    settlement: &Settlement,
    role: &mut ObjectRole,
    counters: &mut crate::state::CounterBag,
) -> Result<(), EngineFault> {
    if settlement.tapped
        && let ObjectRole::Permanent(permanent) = role
    {
        permanent.tapped = true;
    }
    for (counter, count) in &settlement.counters {
        let total = counters
            .entry(super::source_counter::kind_id(*counter))
            .or_insert(CheckedI64::ZERO);
        *total = total
            .checked_add(CheckedI64::new(i64::from(*count)))
            .map_err(|_| EngineFault::ProgramEvaluation)?;
    }
    Ok(())
}

pub(super) fn apply_to_request(
    settlement: &Settlement,
    request: &mut ZoneChangeRequest,
) -> Result<(), EngineFault> {
    if let ZoneDestination::Move { role, counters, .. } = &mut request.destination {
        apply(settlement, role, counters)?;
    }
    Ok(())
}

/// Show the revealed hand cards to every player (CR 701.20a). One batch
/// allocates the grant identities of all cards; each card is named once.
pub(super) fn reveal_events(
    engine: &MagicEngine,
    entrant: ObjectId,
    reveals: &[(PlayerId, ObjectId)],
) -> Result<Vec<MagicEventKind>, EngineFault> {
    if reveals.is_empty() {
        return Ok(Vec::new());
    }
    let cards = reveals
        .iter()
        .map(|(_, card)| *card)
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect::<Vec<_>>();
    let owners = reveals
        .iter()
        .map(|(player, _)| *player)
        .collect::<std::collections::BTreeSet<_>>();
    let viewers = super::query::active_game(&engine.state)
        .players
        .keys()
        .copied()
        .collect::<Vec<_>>();
    let mut events = super::knowledge::objects_mutations(
        engine.rules_query(),
        &RulesSource::Object(ObjectReference::Live(entrant)),
        &viewers,
        &cards,
    )?;
    for event in &mut events {
        for player in &owners {
            super::knowledge::record_observation(event, *player, CardObservation::Revealed);
        }
    }
    Ok(events)
}
