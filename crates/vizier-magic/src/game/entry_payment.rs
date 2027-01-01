//! The offers a permanent makes as it enters, and the entry changes that read
//! the answers (CR 614.1c, 614.12a). The entry value continuation asks before
//! the permanent enters, and the entry commit runs the entry program once.
#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::BTreeSet;

use vizier_content_magic::{
    AbilityDefId, CounterKind, EntryChange, EntryInput, EntryQuestion, EntryTest,
};
use vizier_core::{CheckedI64, ObjectId, PlayerId};

use super::entry_object_payment::{self as object_payment, DECLINE, ObjectPayments};
use super::evaluator::{PredicateInput, predicate_holds};
use super::{EngineFault, MagicEngine};
use crate::cardpack::{EntryPayment, EntryValueChoice, SacrificedLands};
use crate::state::{
    CHOSEN_INTEGER_DESIGNATION, CardObservation, CardSubstrate, DesignationOccurrenceId,
    DesignationState, Duration, MagicEventKind, MagicState, ModeId, ObjectReference, ObjectRole,
    RuleTag, RulesSource, TypedValue, ZoneChangeRequest, ZoneDestination, ZoneKind,
};

/// Marks which card the controller chose to reveal until the entry commits.
const ENTRY_REVEAL_RULE: RuleTag = RuleTag(614_121);

/// Marks which objects the controller chose to pay with, and an accepted offer
/// that costs nothing, until the entry commits.
const ENTRY_OBJECTS_RULE: RuleTag = RuleTag(614_123);

/// What one player already agreed to pay for permanents that enter in the same
/// event, which the question of a later entrant does not offer again.
#[derive(Debug, Clone, Default)]
pub(super) struct Reserved {
    pub life: i64,
    /// Cards that will change zones: the entrants and the cards that earlier
    /// payments move (CR 614.13a, 614.13b).
    pub moved: BTreeSet<ObjectId>,
}

/// Add the cards and permanents that the recorded payments of one entrant
/// move, so that no later entrant can name them (rule 614.13b). One pass over
/// its offers. A payment whose cards this root cannot read adds none.
pub(super) fn claim(
    engine: &MagicEngine,
    player: PlayerId,
    entrant: ObjectId,
    abilities: &[AbilityDefId],
    designations: &[DesignationState],
    moved: &mut BTreeSet<ObjectId>,
) {
    let mut slot = 0_u16;
    for program in engine.pack.entry_programs(abilities) {
        for question in &program.questions {
            let EntryQuestion::Offer(cost) = question else {
                continue;
            };
            let payment = engine.pack.entry_payment(cost);
            if let EntryPayment::Sacrifice {
                count,
                untapped,
                lands,
            } = payment
            {
                if let Some(record) = designations
                    .iter()
                    .find(|record| record.slot == slot && records(record, &payment))
                    && let TypedValue::Integer(value) = record.value
                {
                    let candidates =
                        sacrificeable(engine, (player, entrant, moved), untapped, lands);
                    if let Some(places) = places(value.get(), candidates.len(), count) {
                        moved.extend(places.iter().map(|place| candidates[*place]));
                    }
                }
            } else if let EntryPayment::Objects(objects) = &payment
                && let Some(record) = designations
                    .iter()
                    .find(|record| record.slot == slot && records(record, &payment))
                && let TypedValue::Integer(value) = record.value
            {
                let mut named = ObjectPayments::default();
                let taken = object_payment::take(
                    engine,
                    (player, entrant, moved),
                    objects,
                    value.get(),
                    &mut named,
                    &mut Vec::new(),
                );
                if taken.is_ok() {
                    moved.extend(
                        named
                            .discards
                            .into_iter()
                            .chain(named.unexiled)
                            .chain(named.returned),
                    );
                }
            }
            slot = slot.saturating_add(1);
        }
    }
}

/// What the settled entry programs of one entering permanent change.
#[derive(Default)]
pub(super) struct Settlement {
    pub tapped: bool,
    pub counters: Vec<(CounterKind, u32)>,
    pub life: i64,
    pub reveals: Vec<ObjectId>,
    /// Permanents that the payer sacrifices as the card enters.
    pub sacrifices: Vec<ObjectId>,
    /// Cards that leave a hand or exile as the payment.
    pub payments: ObjectPayments,
    /// Counters that the controller gets.
    pub player_counters: Vec<(CounterKind, u32)>,
    /// The card goes to its owner's graveyard instead of entering.
    pub to_graveyard: bool,
}

/// Marks the permanents that the controller chose to sacrifice until the entry
/// commits.
const ENTRY_SACRIFICE_RULE: RuleTag = RuleTag(614_122);

/// Marks that the controller applies the tapped effect last.
const ENTRY_TAPPED_LAST_RULE: RuleTag = RuleTag(616_101);

/// Each chosen place among the candidates is one digit of this base.
const SACRIFICE_BASE: i64 = 4096;

/// The permanents that a sacrifice of lands can name, in object order. A
/// permanent that already moves with this event is none of them (rule
/// 614.13b). One test for each permanent on the battlefield.
fn sacrificeable(
    engine: &MagicEngine,
    (player, entrant, moved): object_payment::Payer<'_>,
    untapped: bool,
    lands: SacrificedLands,
) -> Vec<ObjectId> {
    let query = engine.rules_query();
    let land = engine.pack.catalog().registries.card_types.id_for("Land");
    let mut permanents = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .filter(|id| {
            let Some(ObjectRole::Permanent(permanent)) = query.object(*id).map(|o| &o.role) else {
                return false;
            };
            if moved.contains(id) {
                return false;
            }
            *id != entrant
                && !permanent.phased_out
                && !(untapped && permanent.tapped)
                && query
                    .current_characteristics_shared(*id)
                    .is_ok_and(|current| {
                        current.controller == Some(player)
                            && match lands {
                                SacrificedLands::Any => land.is_some_and(|land| {
                                    current.type_line.card_types.contains(&land)
                                }),
                                SacrificedLands::Subtype(subtype) => {
                                    subtype.is_some_and(|subtype| {
                                        current.type_line.subtypes.contains(&subtype)
                                    })
                                }
                            }
                    })
        })
        .collect::<Vec<_>>();
    permanents.sort_unstable();
    permanents.truncate(usize::try_from(SACRIFICE_BASE - 1).unwrap_or(usize::MAX));
    permanents
}

/// The places that one recorded number names, in rising order. `None` is a
/// number that names none or one that no choice makes.
fn places(value: i64, candidates: usize, count: u8) -> Option<Vec<usize>> {
    let mut rest = value;
    let mut places = Vec::new();
    while rest > 0 {
        let place = usize::try_from(rest % SACRIFICE_BASE)
            .ok()?
            .checked_sub(1)?;
        if place >= candidates || places.last().is_some_and(|last| *last >= place) {
            return None;
        }
        places.push(place);
        rest /= SACRIFICE_BASE;
    }
    (places.len() == usize::from(count).min(candidates) && !places.is_empty()).then_some(places)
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

/// The number of ways to take the offer. `reserved` is what the player already
/// agreed to pay for permanents that enter at the same time.
pub(super) fn options(
    engine: &MagicEngine,
    player: PlayerId,
    entrant: ObjectId,
    payment: EntryPayment,
    reserved: &Reserved,
) -> u32 {
    match payment {
        EntryPayment::Life(amount) => {
            let total =
                u64::from(amount).saturating_add(u64::try_from(reserved.life).unwrap_or(u64::MAX));
            u32::from(super::life_paid_mana::can_pay_life(engine, player, total))
        }
        EntryPayment::Reveal(subtypes) => {
            u32::try_from(revealable(engine, player, entrant, subtypes).len()).unwrap_or(u32::MAX)
        }
        EntryPayment::TappedLast | EntryPayment::Free => 1,
        EntryPayment::Objects(objects) => {
            let by = (player, entrant, &reserved.moved);
            u32::try_from(object_payment::candidates(engine, by, &objects).len())
                .unwrap_or(u32::MAX)
        }
        EntryPayment::Sacrifice {
            untapped, lands, ..
        } => u32::try_from(
            sacrificeable(engine, (player, entrant, &reserved.moved), untapped, lands).len(),
        )
        .unwrap_or(u32::MAX),
    }
}

pub(super) fn mandatory_placement(payment: &EntryPayment) -> bool {
    matches!(payment, EntryPayment::Objects(objects)
        if matches!(objects.act, vizier_content_magic::EntryAct::PutCounter(_)))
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
    choice: &EntryValueChoice,
    reserved: &Reserved,
) -> bool {
    match choice.clone() {
        EntryValueChoice::Payment(
            payment @ (EntryPayment::Life(_)
            | EntryPayment::Sacrifice { .. }
            | EntryPayment::TappedLast),
        ) => options(engine, player, entrant, payment, reserved) == 0,
        EntryValueChoice::Payment(EntryPayment::Objects(objects)) => {
            object_payment::skips(engine, (player, entrant, &reserved.moved), &objects)
        }
        EntryValueChoice::Payment(EntryPayment::Reveal(_)) => engine
            .objects_in(engine.location(ZoneKind::Hand, Some(player)))
            .iter()
            .all(|card| *card == entrant),
        // A copy question is listed only while an object can be copied.
        EntryValueChoice::Payment(EntryPayment::Free)
        | EntryValueChoice::CopySource
        | EntryValueChoice::CopyHost
        | EntryValueChoice::Profile(_)
        | EntryValueChoice::Stored(_) => false,
        // With no other creature, nothing is chosen.
        EntryValueChoice::Value(vizier_content_magic::EntryValueKind::OtherCreature) => {
            super::entry_values::other_creatures(engine, entrant, player).is_empty()
        }
        EntryValueChoice::Value(_)
        | EntryValueChoice::ColorPair { .. }
        | EntryValueChoice::DifferentBasicLandType => {
            matches!(
                choice.kind(),
                Some(
                    vizier_content_magic::EntryValueKind::Opponent
                        | vizier_content_magic::EntryValueKind::ControllingOpponent
                        | vizier_content_magic::EntryValueKind::LookedAtOpponent
                )
            ) && super::entry_values::opponents(engine, player).is_empty()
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
    payment: &EntryPayment,
    reserved: &Reserved,
    ordinal: i64,
) -> bool {
    let options = options(engine, player, entrant, payment.clone(), reserved);
    if let EntryPayment::Objects(objects) = payment {
        return object_payment::admits(objects, options, hand_is_hidden(engine, player), ordinal);
    }
    if let EntryPayment::Sacrifice { count, .. } = payment {
        return usize::try_from(options)
            .is_ok_and(|options| places(ordinal, options, *count).is_some());
    }
    u32::try_from(ordinal).is_ok_and(|ordinal| {
        ordinal > 0
            && (ordinal <= options
                || match payment {
                    EntryPayment::Life(_)
                    | EntryPayment::Free
                    | EntryPayment::TappedLast
                    | EntryPayment::Objects(_)
                    | EntryPayment::Sacrifice { .. } => false,
                    EntryPayment::Reveal(_) => hand_is_hidden(engine, player),
                })
    })
}

/// The smallest and largest number of modes that the payer picks, and the
/// modes. Declining is a mode of its own, so that a question stands even when
/// the offer cannot be taken; the ways to take it follow. A sacrifice has no
/// mode that declines it.
pub(super) fn modes(payment: &EntryPayment, options: u32) -> (u32, u32, Vec<ModeId>) {
    if let EntryPayment::Sacrifice { count, .. } = payment {
        let picks = u32::from(*count).min(options);
        return (picks, picks, (1..=options).map(ModeId).collect());
    }
    if let EntryPayment::Objects(objects) = payment {
        return object_payment::modes(objects, options);
    }
    (
        1,
        1,
        (DECLINE..=options.saturating_add(DECLINE))
            .map(ModeId)
            .collect(),
    )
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
    reserved: &Reserved,
    modes: &[ModeId],
) -> Option<Option<TypedValue>> {
    if let EntryPayment::Objects(objects) = &payment {
        let options = options(engine, player, entrant, payment.clone(), reserved);
        return object_payment::answer(objects, options, modes);
    }
    if let EntryPayment::Sacrifice { count, .. } = payment {
        let options = options(engine, player, entrant, payment, reserved);
        let mut picked = modes.iter().map(|mode| mode.0).collect::<Vec<_>>();
        picked.sort_unstable();
        picked.dedup();
        if picked.len() != modes.len()
            || picked.len() != usize::try_from(u32::from(count).min(options)).ok()?
            || picked.iter().any(|mode| *mode == 0 || *mode > options)
            || picked.is_empty()
        {
            return None;
        }
        let value = picked.iter().rev().fold(0_i64, |value, mode| {
            value * SACRIFICE_BASE + i64::from(*mode)
        });
        return Some(Some(TypedValue::Integer(CheckedI64::new(value))));
    }
    let [mode] = modes else {
        return None;
    };
    if mode.0 == DECLINE {
        return Some(None);
    }
    let ordinal = mode.0.checked_sub(DECLINE)?;
    (1..=options(engine, player, entrant, payment, reserved))
        .contains(&ordinal)
        .then(|| Some(TypedValue::Integer(CheckedI64::new(i64::from(ordinal)))))
}

/// Name each way to take the offer, for the payer only.
pub(super) fn labels(
    engine: &MagicEngine,
    player: PlayerId,
    entrant: ObjectId,
    payment: EntryPayment,
    reserved: &Reserved,
) -> std::collections::BTreeMap<u32, String> {
    let ways: Vec<(u32, String)> = match payment {
        EntryPayment::Life(amount) => vec![(1, format!("Pay {amount} life"))],
        EntryPayment::Free => vec![(1, "Accept".to_owned())],
        EntryPayment::TappedLast => vec![(1, "Enter tapped".to_owned())],
        EntryPayment::Objects(objects) => {
            let by = (player, entrant, &reserved.moved);
            return object_payment::labels(engine, by, &objects);
        }
        EntryPayment::Reveal(subtypes) => (1_u32..)
            .zip(revealable(engine, player, entrant, subtypes))
            .filter_map(|(ordinal, card)| {
                let face = engine.pack.default_face(engine.card_definition(card)?)?;
                let name = engine.pack.catalog().registries.card_names.get(face.name)?;
                Some((ordinal, format!("Reveal {}", name.external_id)))
            })
            .collect(),
        EntryPayment::Sacrifice {
            untapped, lands, ..
        } => {
            return (1_u32..)
                .zip(sacrificeable(
                    engine,
                    (player, entrant, &reserved.moved),
                    untapped,
                    lands,
                ))
                .filter_map(|(place, permanent)| {
                    let face = engine
                        .pack
                        .default_face(engine.card_definition(permanent)?)?;
                    let name = engine.pack.catalog().registries.card_names.get(face.name)?;
                    Some((place, format!("Sacrifice {}", name.external_id)))
                })
                .collect();
        }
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
    payment: &EntryPayment,
    slot: u16,
    value: TypedValue,
) -> DesignationState {
    match payment {
        EntryPayment::Life(amount) => super::entry_life_payment::designation(
            engine,
            slot,
            CheckedI64::new(i64::from(*amount)),
        ),
        EntryPayment::Free | EntryPayment::Objects(_) => DesignationState {
            id: DesignationOccurrenceId(engine.state.next_transaction.0),
            kind: CHOSEN_INTEGER_DESIGNATION,
            slot,
            value,
            source: RulesSource::Rule(ENTRY_OBJECTS_RULE),
            created_at: engine.state.next_timestamp,
            duration: Duration::Permanent,
        },
        EntryPayment::Sacrifice { .. } => DesignationState {
            id: DesignationOccurrenceId(engine.state.next_transaction.0),
            kind: CHOSEN_INTEGER_DESIGNATION,
            slot,
            value,
            source: RulesSource::Rule(ENTRY_SACRIFICE_RULE),
            created_at: engine.state.next_timestamp,
            duration: Duration::Permanent,
        },
        EntryPayment::TappedLast => DesignationState {
            id: DesignationOccurrenceId(engine.state.next_transaction.0),
            kind: CHOSEN_INTEGER_DESIGNATION,
            slot,
            value,
            source: RulesSource::Rule(ENTRY_TAPPED_LAST_RULE),
            created_at: engine.state.next_timestamp,
            duration: Duration::Permanent,
        },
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

fn records(designation: &DesignationState, payment: &EntryPayment) -> bool {
    match payment {
        EntryPayment::Free | EntryPayment::Objects(_) => {
            designation.kind == CHOSEN_INTEGER_DESIGNATION
                && designation.source == RulesSource::Rule(ENTRY_OBJECTS_RULE)
        }
        EntryPayment::Life(_) => super::entry_life_payment::paid(designation).is_some(),
        EntryPayment::TappedLast => designation.source == RulesSource::Rule(ENTRY_TAPPED_LAST_RULE),
        EntryPayment::Reveal(_) => {
            designation.kind == CHOSEN_INTEGER_DESIGNATION
                && designation.source == RulesSource::Rule(ENTRY_REVEAL_RULE)
        }
        EntryPayment::Sacrifice { .. } => {
            designation.kind == CHOSEN_INTEGER_DESIGNATION
                && designation.source == RulesSource::Rule(ENTRY_SACRIFICE_RULE)
        }
    }
}

/// Whether the entry programs make the permanent enter tapped, when `paid`
/// says which of their offers, in order, were accepted. No cost is taken, so
/// this also reads a payer whose hand is hidden.
pub(super) fn own_tapped(
    engine: &MagicEngine,
    player: PlayerId,
    abilities: &[AbilityDefId],
    paid: &[bool],
) -> Result<bool, EngineFault> {
    let mut settlement = Settlement::default();
    let mut answers = paid.iter().copied();
    for program in engine.pack.entry_programs(abilities) {
        let paid = program
            .questions
            .iter()
            .filter(|question| matches!(question, EntryQuestion::Offer(_)))
            .map(|_| answers.next().unwrap_or(false).then_some(1))
            .collect::<Vec<_>>();
        change(engine, player, &program.changes, &paid, &mut settlement)?;
    }
    Ok(settlement.tapped)
}

/// Whether the controller chose that the effect that says tapped applies last.
pub(super) fn chose_tapped_last(designations: &[DesignationState]) -> bool {
    designations
        .iter()
        .any(|record| records(record, &EntryPayment::TappedLast))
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
    moved: &BTreeSet<ObjectId>,
) -> Result<Settlement, EngineFault> {
    let mut settlement = Settlement::default();
    // No ability asks this question: the entry rules do.
    if let Some(index) = designations
        .iter()
        .position(|record| records(record, &EntryPayment::TappedLast))
    {
        designations.remove(index);
        settlement.tapped = true;
    }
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
                .position(|record| record.slot == slot && records(record, &payment));
            if let Some(index) = record {
                let record = designations.remove(index);
                let by = (player, entrant, moved);
                let named = take(engine, by, payment, &record, &mut settlement)?;
                paid.push(Some(named));
            } else {
                paid.push(None);
                settlement.to_graveyard |= match payment {
                    EntryPayment::Sacrifice { .. } => true,
                    EntryPayment::Objects(objects) => objects.otherwise_graveyard,
                    EntryPayment::Life(_)
                    | EntryPayment::Free
                    | EntryPayment::TappedLast
                    | EntryPayment::Reveal(_) => false,
                };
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
    by: object_payment::Payer<'_>,
    payment: EntryPayment,
    record: &DesignationState,
    settlement: &mut Settlement,
) -> Result<u32, EngineFault> {
    let (player, entrant, _) = by;
    let TypedValue::Integer(value) = record.value else {
        return Err(EngineFault::InvalidInFlightChoices);
    };
    let mut named = 1;
    match payment {
        EntryPayment::Free => {}
        EntryPayment::Objects(objects) => {
            named = object_payment::take(
                engine,
                by,
                &objects,
                value.get(),
                &mut settlement.payments,
                &mut settlement.reveals,
            )?;
        }
        EntryPayment::Sacrifice {
            count,
            untapped,
            lands,
        } => {
            let candidates = sacrificeable(engine, by, untapped, lands);
            let places = places(value.get(), candidates.len(), count)
                .ok_or(EngineFault::InvalidInFlightChoices)?;
            // The offers of one entrant can name the same permanent; it pays
            // once (rule 614.13b).
            let picked = places
                .iter()
                .map(|place| candidates[*place])
                .filter(|id| !settlement.sacrifices.contains(id))
                .collect::<Vec<_>>();
            settlement.to_graveyard |= picked.len() < usize::from(count);
            settlement.sacrifices.extend(picked);
        }
        EntryPayment::TappedLast => settlement.tapped = true,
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
    Ok(named)
}

fn change(
    engine: &MagicEngine,
    player: PlayerId,
    changes: &[EntryChange],
    paid: &[Option<u32>],
    settlement: &mut Settlement,
) -> Result<(), EngineFault> {
    for entry in changes {
        match entry {
            EntryChange::Tapped => settlement.tapped = true,
            EntryChange::Counters { counter, count } => {
                settlement.counters.push((*counter, *count));
            }
            EntryChange::PlayerCounters { counter, count } => {
                settlement.player_counters.push((*counter, *count));
            }
            EntryChange::CountersPerPaid { counter, offer } => {
                let count = paid
                    .get(*offer)
                    .ok_or(EngineFault::InvalidInFlightChoices)?;
                if let Some(count) = count.filter(|count| *count > 0) {
                    settlement.counters.push((*counter, count));
                }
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
    paid: &[Option<u32>],
) -> Result<bool, EngineFault> {
    match test {
        EntryTest::Paid(offer) => paid
            .get(*offer)
            .map(Option::is_some)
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
    engine: &MagicEngine,
    settlement: &Settlement,
    request: &mut ZoneChangeRequest,
) -> Result<(), EngineFault> {
    if settlement.to_graveyard {
        let owner = engine
            .owner(request.object)
            .ok_or(EngineFault::CreatureOwner)?;
        *request = ZoneChangeRequest::move_to(
            request.object,
            engine.state.active_game_id(),
            engine.location(ZoneKind::Graveyard, Some(owner)),
            crate::state::RegionPlacement::Top,
            ObjectRole::ZoneCard,
        );
        return Ok(());
    }
    if let ZoneDestination::Move { role, counters, .. } = &mut request.destination {
        apply(settlement, role, counters)?;
    }
    Ok(())
}

/// The movements that the accepted offers make: the sacrifices and the cards
/// that leave a hand or exile.
pub(super) fn payment_requests(
    engine: &MagicEngine,
    sacrifices: &[ObjectId],
    payments: &ObjectPayments,
) -> Result<Vec<ZoneChangeRequest>, EngineFault> {
    let mut requests = sacrifice_requests(engine, sacrifices)?;
    requests.extend(object_payment::requests(engine, payments)?);
    Ok(requests)
}

/// What the accepted offers do before the permanent moves: the revealed cards
/// are shown and the paid cards and permanents leave.
pub(super) struct Payment {
    pub events: Vec<MagicEventKind>,
    /// The game after the movements, which the entry reads. `None` when
    /// nothing moved.
    pub after: Option<Box<MagicEngine>>,
}

pub(super) fn pay(
    engine: &MagicEngine,
    player: PlayerId,
    entrant: ObjectId,
    settlement: &Settlement,
) -> Result<Payment, EngineFault> {
    let reveals = settlement
        .reveals
        .iter()
        .map(|card| (player, *card))
        .collect::<Vec<_>>();
    let mut events = reveal_events(engine, entrant, &reveals)?;
    object_payment::place(engine, &settlement.payments, &mut events)?;
    let requests = payment_requests(engine, &settlement.sacrifices, &settlement.payments)?;
    if requests.is_empty() {
        return Ok(Payment {
            events,
            after: None,
        });
    }
    let batch = engine
        .zone_batch(&requests)
        .map_err(|_| EngineFault::ZoneChange)?;
    let mut after = Box::new(engine.clone());
    crate::state::apply_zone_change_batch_in_event(&mut after.state, &batch)
        .map_err(|_| EngineFault::ZoneChange)?;
    events.insert(0, MagicEventKind::ZoneChanged(batch));
    Ok(Payment {
        events,
        after: Some(after),
    })
}

/// Preserve the source of an entry copy that an accepted offer moves.
pub(super) fn rebind_copy<'a>(
    copy: &mut crate::state::CopyState,
    events: impl IntoIterator<Item = &'a MagicEventKind>,
) {
    for event in events {
        if let MagicEventKind::ZoneChanged(batch) = event {
            for transition in &batch.transitions {
                for layer in std::iter::once((&mut copy.copied_from, &mut copy.creator)).chain(
                    copy.beneath
                        .iter_mut()
                        .map(|layer| (&mut layer.copied_from, &mut layer.creator)),
                ) {
                    if *layer.0 == ObjectReference::Live(transition.old_object) {
                        *layer.0 = ObjectReference::LastKnown(transition.last_known.id);
                    }
                    if *layer.1 == Some(ObjectReference::Live(transition.old_object)) {
                        *layer.1 = Some(ObjectReference::LastKnown(transition.last_known.id));
                    }
                }
            }
        }
    }
}

/// The counters that the controller gets as the permanent enters.
pub(super) fn counter_events(
    engine: &MagicEngine,
    player: PlayerId,
    counters: &[(CounterKind, u32)],
    events: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    for (counter, count) in counters {
        super::source_counter::change_player(
            engine.rules_query(),
            player,
            counter.runtime_tag(),
            i64::from(*count),
            events,
        )?;
    }
    Ok(())
}

/// The life that the controller pays, with `earlier` life of the same entry,
/// and the counters that they get.
pub(super) fn append_player_changes(
    engine: &MagicEngine,
    player: PlayerId,
    earlier: Option<i64>,
    settlement: &Settlement,
    events: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    let life = if settlement.life > 0 {
        Some(earlier.unwrap_or(0).saturating_add(settlement.life))
    } else {
        earlier
    };
    if let Some(life) = life {
        super::trigger_effect::push_life_change(engine.rules_query(), events, player, -life)?;
    }
    counter_events(engine, player, &settlement.player_counters, events)
}

/// The movements that sacrifice the chosen permanents.
fn sacrifice_requests(
    engine: &MagicEngine,
    sacrifices: &[ObjectId],
) -> Result<Vec<ZoneChangeRequest>, EngineFault> {
    sacrifices
        .iter()
        .map(|object| super::forced_sacrifice::sacrifice_request(engine, *object))
        .collect()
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
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect::<Vec<_>>();
    let owners = reveals
        .iter()
        .map(|(player, _)| *player)
        .collect::<BTreeSet<_>>();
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
