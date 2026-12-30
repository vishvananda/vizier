//! A printed cost with several components, such as "pay 2 life and sacrifice a
//! Swamp" (CR 601.2h, 602.2b). Each component has a number of object slots, no
//! object fills two slots, and a payer can name the objects in any order.
//! Components can take overlapping pools, so a set of chosen objects is legal
//! when a bipartite matching puts each of them in its own slot and fills the
//! rest. The offer, the automatic payment, the staged choice and the plan all
//! read that one matching. The chosen objects are kept in the order of the
//! slots that they fill.
//!
//! For `s` slots and `n` objects in a zone, one matching costs `O(s * s * n)`,
//! and one offer is one matching and `O(s * s)` further steps. `s` is at most
//! `MAXIMUM_COST_LIST_OBJECTS`.
use std::collections::{BTreeMap, BTreeSet};

use super::{
    AdditionalCostDefinition, DiscardCause, LastKnownId, MagicEngine, MagicEventKind, ObjectId,
    ObjectReference, PlayerId, StackChoices, ZoneKind, ZoneMoveReason, chosen_discard, life,
    sacrifice,
};
use crate::game::in_flight::InFlightSubject;
use vizier_content_magic::{
    ActivationSourceDisposition, CostListAct, CostListPart, cost_list_part, cost_list_payable,
};

/// The components of a list this owner pays.
struct List<'a> {
    costs: &'a [AdditionalCostDefinition],
    parts: Vec<CostListPart>,
    /// For each object slot, the index of the component that owns it.
    slots: Vec<usize>,
}

/// `None` for a list that one payment cannot fill.
fn list(costs: &[AdditionalCostDefinition]) -> Option<List<'_>> {
    if !cost_list_payable(costs) {
        return None;
    }
    let parts = costs
        .iter()
        .map(cost_list_part)
        .collect::<Option<Vec<_>>>()?;
    let mut slots = Vec::new();
    for (index, part) in parts.iter().enumerate() {
        if let CostListPart::Objects { count, .. } = part {
            slots.extend(std::iter::repeat_n(index, *count));
        }
    }
    Some(List {
        costs,
        parts,
        slots,
    })
}

/// Whether an announced cost has several parts that no single-cost owner and
/// no chosen-discard group pays. An announced number of cards to exile from
/// the hand takes several objects, so it is paid here too.
pub(super) fn is_composite(costs: &[AdditionalCostDefinition]) -> bool {
    let several = costs.len() >= 2
        || matches!(
            costs,
            [
                AdditionalCostDefinition::ExileCardFromHand { count: 2.., .. }
                    | AdditionalCostDefinition::ExileTopColoredCardsFromYourGraveyard { .. }
            ]
        );
    several && !chosen_discard::is_group(costs) && list(costs).is_some()
}

/// Whether this owner pays the list. It pays every list of a resolution
/// payment, of any length.
pub(super) fn owns(
    engine: &MagicEngine,
    subject: InFlightSubject,
    costs: &[AdditionalCostDefinition],
) -> bool {
    resolution_parts(engine, subject).is_some() || is_composite(costs)
}

/// The parts that a resolving ability's payer pays beside mana (CR 118.12).
pub(in crate::game) fn resolution_parts(
    engine: &MagicEngine,
    subject: InFlightSubject,
) -> Option<&[AdditionalCostDefinition]> {
    if !matches!(subject, InFlightSubject::ResolutionAbility(_)) {
        return None;
    }
    let payment = engine
        .ability_for_subject(subject)?
        .resolution_payment
        .as_ref()?;
    if let vizier_content_magic::ResolutionPaymentCost::CostList { parts, .. } = &payment.cost {
        Some(parts)
    } else {
        None
    }
}

pub(super) fn count(costs: &[AdditionalCostDefinition]) -> Option<usize> {
    list(costs).map(|list| list.slots.len())
}

/// The component of the first slot that no chosen object fills, for
/// presentation.
pub(in crate::game) fn open_cost<'a>(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
    costs: &'a [AdditionalCostDefinition],
    choices: &StackChoices,
) -> Option<&'a AdditionalCostDefinition> {
    let list = list(costs)?;
    let matched = Matched::new(engine, player, subject, &list, choices)?;
    let slot = (0..list.slots.len()).find(|slot| {
        !matched
            .slot_of
            .iter()
            .any(|(object, held)| held == slot && matched.chosen.contains(object))
    })?;
    costs.get(*list.slots.get(slot)?)
}

/// The source that the activation's own cost moves. No component can take it.
pub(in crate::game) fn departing_source(
    engine: &MagicEngine,
    subject: InFlightSubject,
) -> Option<ObjectId> {
    let InFlightSubject::ActivatedAbility(activation) = subject else {
        return None;
    };
    let leaves = engine.ability_for_subject(subject).is_some_and(|ability| {
        ability
            .activation
            .as_ref()
            .is_some_and(|cost| cost.source_disposition != ActivationSourceDisposition::None)
    });
    leaves.then_some(activation.source)
}

/// The zone that holds the objects of one component.
pub(super) fn zone_of(act: CostListAct) -> ZoneKind {
    match act {
        CostListAct::Depart | CostListAct::Stay => ZoneKind::Battlefield,
        CostListAct::Hand => ZoneKind::Hand,
        CostListAct::Graveyard => ZoneKind::Graveyard,
    }
}

pub(super) fn accepts(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
    cost: &AdditionalCostDefinition,
    object: ObjectId,
    choices: &StackChoices,
) -> bool {
    if departing_source(engine, subject) == Some(object) {
        return false;
    }
    match cost {
        AdditionalCostDefinition::ExileTopColoredCardsFromYourGraveyard {
            count,
            color,
            exclude_source,
        } => {
            engine
                .graveyard_top_colored(player, subject.object(), *count, *color, *exclude_source)
                .is_some_and(|objects| {
                    objects.len() == usize::from(*count) && objects.contains(&object)
                })
                && !engine.selected_mana_activation_disposes(object)
        }
        AdditionalCostDefinition::DiscardChosenCard => {
            chosen_discard::eligible(engine, player, subject, object)
        }
        AdditionalCostDefinition::DiscardCard { color, nonmatching } => {
            chosen_discard::eligible(engine, player, subject, object)
                && engine.colored_discard_cost_object_matches(player, *color, *nonmatching, object)
        }
        AdditionalCostDefinition::TapPermanent(predicate)
        | AdditionalCostDefinition::TapPermanentCount { predicate, .. } => {
            engine.tap_cost_object_matches(player, subject, predicate, object)
                && !engine.selected_mana_activation_disposes(object)
        }
        cost => {
            engine.additional_cost_object_matches(player, subject, cost, object, choices)
                && !engine.selected_mana_activation_disposes(object)
        }
    }
}

/// The objects that each component accepts, from one pass over its zone. A
/// component without objects has an empty pool.
fn pools(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
    list: &List<'_>,
    choices: &StackChoices,
) -> Vec<Vec<ObjectId>> {
    list.parts
        .iter()
        .zip(list.costs)
        .map(|(part, cost)| {
            let CostListPart::Objects { act, .. } = part else {
                return Vec::new();
            };
            let zone = zone_of(*act);
            let location = engine.location(zone, (zone != ZoneKind::Battlefield).then_some(player));
            engine
                .objects_in(location)
                .iter()
                .copied()
                .filter(|object| accepts(engine, player, subject, cost, *object, choices))
                .collect()
        })
        .collect()
}

/// One augmenting path of the matching from `slot`.
fn augment(
    slot: usize,
    pools: &[Vec<ObjectId>],
    matched: &mut BTreeMap<ObjectId, usize>,
    seen: &mut BTreeSet<ObjectId>,
) -> bool {
    for &object in &pools[slot] {
        if !seen.insert(object) {
            continue;
        }
        let taken = matched.get(&object).copied();
        if taken.is_none_or(|other| augment(other, pools, matched, seen)) {
            matched.insert(object, slot);
            return true;
        }
    }
    false
}

/// A slot for one chosen object, which moves an earlier chosen object when
/// that one has another slot.
fn seat(
    object: ObjectId,
    slots: &[usize],
    accepted: &[BTreeSet<ObjectId>],
    held: &mut BTreeMap<usize, ObjectId>,
    seen: &mut BTreeSet<usize>,
) -> bool {
    for (slot, _) in slots.iter().enumerate() {
        if !accepted[slot].contains(&object) || !seen.insert(slot) {
            continue;
        }
        let taken = held.get(&slot).copied();
        if taken.is_none_or(|other| seat(other, slots, accepted, held, seen)) {
            held.insert(slot, object);
            return true;
        }
    }
    false
}

/// Chosen slots of a deterministic component must be its initial sequence.
fn ordered_slot_prefix(slots: &[usize], selected: &[usize]) -> bool {
    slots.starts_with(selected)
}

/// One distinct object for each slot, with every chosen object among them.
struct Matched {
    pools: Vec<Vec<ObjectId>>,
    accepted: Vec<BTreeSet<ObjectId>>,
    chosen: BTreeSet<ObjectId>,
    slot_of: BTreeMap<ObjectId, usize>,
}

impl Matched {
    /// `None` when the chosen objects cannot each fill a slot and leave a way
    /// to fill the rest. The result depends on the set of chosen objects and
    /// not on their order.
    fn new(
        engine: &MagicEngine,
        player: PlayerId,
        subject: InFlightSubject,
        list: &List<'_>,
        choices: &StackChoices,
    ) -> Option<Self> {
        let mut chosen = BTreeSet::new();
        for reference in choices.ordered_objects.iter().take(list.slots.len()) {
            let ObjectReference::Live(object) = reference else {
                return None;
            };
            if !chosen.insert(*object) {
                return None;
            }
        }
        let part_pools = pools(engine, player, subject, list, choices);
        let mut pools = Vec::with_capacity(list.slots.len());
        for (slot, &owner) in list.slots.iter().enumerate() {
            let pool = match &list.costs[owner] {
                AdditionalCostDefinition::ExileTopColoredCardsFromYourGraveyard {
                    count,
                    color,
                    exclude_source,
                } => {
                    let ordered = engine.graveyard_top_colored(
                        player,
                        subject.object(),
                        *count,
                        *color,
                        *exclude_source,
                    )?;
                    if ordered.len() != usize::from(*count) {
                        return None;
                    }
                    let offset = list.slots[..slot]
                        .iter()
                        .filter(|&&part| part == owner)
                        .count();
                    let object = *ordered.get(offset)?;
                    part_pools[owner]
                        .iter()
                        .copied()
                        .filter(|id| *id == object)
                        .collect()
                }
                _ => part_pools[owner].clone(),
            };
            pools.push(pool);
        }
        let accepted = pools
            .iter()
            .map(|pool| pool.iter().copied().collect::<BTreeSet<_>>())
            .collect::<Vec<_>>();
        let mut held = BTreeMap::new();
        for &object in &chosen {
            if !seat(
                object,
                &list.slots,
                &accepted,
                &mut held,
                &mut BTreeSet::new(),
            ) {
                return None;
            }
        }
        let mut slot_of = held
            .iter()
            .map(|(&slot, &object)| (object, slot))
            .collect::<BTreeMap<_, _>>();
        for slot in 0..list.slots.len() {
            // An augmenting path moves objects and never leaves one unmatched.
            if !held.contains_key(&slot)
                && !augment(slot, &pools, &mut slot_of, &mut BTreeSet::new())
            {
                return None;
            }
        }
        // A deterministic component is paid in its own top-to-bottom order,
        // even when other components' choices are interleaved with it.
        for (owner, cost) in list.costs.iter().enumerate() {
            if let AdditionalCostDefinition::ExileTopColoredCardsFromYourGraveyard { .. } = cost {
                let slots = list
                    .slots
                    .iter()
                    .enumerate()
                    .filter_map(|(slot, &part)| (part == owner).then_some(slot))
                    .collect::<Vec<_>>();
                let selected = choices
                    .ordered_objects
                    .iter()
                    .take(list.slots.len())
                    .filter_map(|reference| match reference {
                        ObjectReference::Live(object) => slot_of.get(object).copied(),
                        ObjectReference::LastKnown(_) => None,
                    })
                    .filter(|slot| list.slots[*slot] == owner)
                    .collect::<Vec<_>>();
                if !ordered_slot_prefix(&slots, &selected) {
                    return None;
                }
            }
        }
        Some(Self {
            pools,
            accepted,
            chosen,
            slot_of,
        })
    }

    /// The unchosen objects that can join the chosen ones. A slot can take a
    /// new object when its own object is not chosen, or can move to a slot
    /// that can.
    fn open_objects(&self, slots: &[usize]) -> Vec<ObjectId> {
        let held = self
            .slot_of
            .iter()
            .map(|(&object, &slot)| (slot, object))
            .collect::<BTreeMap<_, _>>();
        let mut open = (0..slots.len())
            .map(|slot| {
                held.get(&slot)
                    .is_none_or(|object| !self.chosen.contains(object))
            })
            .collect::<Vec<_>>();
        let mut grown = true;
        while grown {
            grown = false;
            for slot in 0..slots.len() {
                let moves = !open[slot]
                    && held.get(&slot).is_some_and(|object| {
                        (0..slots.len())
                            .any(|other| open[other] && self.accepted[other].contains(object))
                    });
                if moves {
                    open[slot] = true;
                    grown = true;
                }
            }
        }
        let mut seen = BTreeSet::new();
        let mut objects = Vec::new();
        for (slot, _) in slots.iter().enumerate() {
            if open[slot] {
                objects.extend(
                    self.pools[slot]
                        .iter()
                        .copied()
                        .filter(|object| !self.chosen.contains(object) && seen.insert(*object)),
                );
            }
        }
        objects
    }
}

/// The objects that can be chosen next, those of the earliest slot first. A
/// player pays a whole cost at once, so these are the objects of every part
/// that is still open.
pub(super) fn candidates(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
    costs: &[AdditionalCostDefinition],
    choices: &StackChoices,
) -> Vec<ObjectId> {
    let Some(list) = list(costs) else {
        return Vec::new();
    };
    if choices.ordered_objects.len() >= list.slots.len() {
        return Vec::new();
    }
    let candidates = Matched::new(engine, player, subject, &list, choices)
        .map_or_else(Vec::new, |matched| matched.open_objects(&list.slots));
    if !costs.iter().any(|cost| {
        matches!(
            cost,
            AdditionalCostDefinition::ExileTopColoredCardsFromYourGraveyard { .. }
        )
    }) {
        return candidates;
    }
    candidates
        .into_iter()
        .filter(|object| {
            let mut next = choices.clone();
            next.ordered_objects.push(ObjectReference::Live(*object));
            Matched::new(engine, player, subject, &list, &next).is_some()
        })
        .collect()
}

impl MagicEngine {
    /// The chosen objects of a payment with several parts in the order of the
    /// slots that they fill. Objects beyond the printed slots keep their
    /// place. `None` is a payment whose chosen objects need no order.
    pub(in crate::game) fn slot_ordered_cost_objects(
        &self,
        player: PlayerId,
        subject: InFlightSubject,
        choices: &StackChoices,
    ) -> Option<Vec<ObjectReference>> {
        let costs = self.additional_costs_for_subject(subject, choices)?;
        if !owns(self, subject, &costs) {
            return None;
        }
        let list = list(&costs)?;
        let matched = Matched::new(self, player, subject, &list, choices)?;
        let mut ordered = choices.ordered_objects.clone();
        let printed = ordered.len().min(list.slots.len());
        ordered[..printed].sort_by_key(|reference| {
            if let ObjectReference::Live(object) = reference {
                matched.slot_of.get(object).copied()
            } else {
                None
            }
        });
        Some(ordered)
    }
}

/// The chosen objects each fill a slot, once, and the player can pay every
/// component that takes no object.
fn prefix_is_legal(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
    list: &List<'_>,
    choices: &StackChoices,
) -> bool {
    list.parts.iter().zip(list.costs).all(|(part, cost)| {
        matches!(part, CostListPart::Objects { .. } | CostListPart::Mana)
            || resource_is_payable(engine, player, subject, cost, choices)
    }) && Matched::new(engine, player, subject, list, choices).is_some()
}

fn resource_is_payable(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
    cost: &AdditionalCostDefinition,
    choices: &StackChoices,
) -> bool {
    match cost {
        AdditionalCostDefinition::PayLife(amount) => {
            life::satisfied(engine, player, subject, amount, choices)
        }
        // The payer names these counters while other parts are chosen.
        cost @ AdditionalCostDefinition::RemoveAnyCounters { .. } => {
            super::any_counters::has_capacity(
                engine,
                player,
                subject,
                cost,
                choices.counter_picks(),
            )
        }
        cost => resource_mutations(
            engine,
            player,
            subject,
            cost,
            choices,
            &[],
            &mut Vec::new(),
            &mut Vec::new(),
        )
        .is_some(),
    }
}

/// The payment of a component that takes no object. `None` when it cannot be
/// paid, or for a component that takes objects.
#[allow(
    clippy::too_many_arguments,
    reason = "Payment keeps the canonical planner's explicit inputs"
)]
fn resource_mutations(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
    cost: &AdditionalCostDefinition,
    choices: &StackChoices,
    preceding_mutations: &[MagicEventKind],
    mutations: &mut Vec<MagicEventKind>,
    random_discards: &mut Vec<crate::game::random_discard::RandomDiscardInstruction>,
) -> Option<()> {
    let mut prior = preceding_mutations.to_vec();
    prior.extend(mutations.iter().cloned());
    match cost {
        AdditionalCostDefinition::PayLife(amount) => {
            mutations
                .extend(engine.printed_life_payment(player, subject, amount, choices, &prior)?);
        }
        // The batch is planned after the rest of the payment.
        AdditionalCostDefinition::MoveLibraryTop { count, .. } => {
            if !super::library_top::payable(engine, player, *count) {
                return None;
            }
        }
        AdditionalCostDefinition::PayPlayerCounters { counter, count } => {
            if *counter != vizier_content_magic::CounterKind::Energy || *count == 0 {
                return None;
            }
            mutations.extend(crate::game::player_counter_cost::plan(
                engine,
                player,
                *counter,
                &[u64::from(*count)],
                &prior,
            )?);
        }
        AdditionalCostDefinition::DiscardRandomCards(count) => {
            let held = engine
                .objects_in(engine.location(ZoneKind::Hand, Some(player)))
                .iter()
                .filter(|card| **card != subject.object())
                .count();
            if *count == 0 || held < usize::from(*count) {
                return None;
            }
            random_discards.push(crate::game::random_discard::RandomDiscardInstruction {
                player,
                count: i64::from(*count),
                cause: DiscardCause::Cost,
                library_top: Vec::new(),
                selection: None,
            });
        }
        AdditionalCostDefinition::ExertSource => {
            if !crate::game::exert::can_pay(engine, subject) {
                return None;
            }
            engine.plan_exert_source_cost(subject, player, mutations)?;
        }
        cost @ AdditionalCostDefinition::PutSourceCounters { .. } => {
            super::source_counters::append(
                engine, player, subject, cost, choices, &prior, mutations,
            )?;
        }
        AdditionalCostDefinition::ForecastReveal { .. } => {
            if !crate::game::forecast::can_reveal(engine, player, subject) {
                return None;
            }
        }
        AdditionalCostDefinition::Flash(_) | AdditionalCostDefinition::Waterbend(_) => {}
        cost @ AdditionalCostDefinition::RemoveAnyCounters { .. } => {
            super::any_counters::append(
                engine,
                player,
                subject,
                cost,
                choices.counter_picks(),
                &prior,
                mutations,
            )?;
        }
        AdditionalCostDefinition::SacrificePermanent(_)
        | AdditionalCostDefinition::SacrificeAnotherPermanent(_)
        | AdditionalCostDefinition::SacrificeTokenSubtype(_)
        | AdditionalCostDefinition::SacrificeAttachedCreature
        | AdditionalCostDefinition::SacrificePermanents { .. }
        | AdditionalCostDefinition::ReturnPermanentsToHand { .. }
        | AdditionalCostDefinition::ExilePermanent(_)
        | AdditionalCostDefinition::TapPermanent(_)
        | AdditionalCostDefinition::Blight(_)
        | AdditionalCostDefinition::TapPermanentCount { .. }
        | AdditionalCostDefinition::DiscardChosenCard
        | AdditionalCostDefinition::DiscardCard { .. }
        | AdditionalCostDefinition::ExileCardFromHand { .. }
        | AdditionalCostDefinition::RevealCardsFromHand { .. }
        | AdditionalCostDefinition::DiscardPermanentsOfType { .. }
        | AdditionalCostDefinition::DiscardMatching { .. }
        | AdditionalCostDefinition::ExileCardsFromYourGraveyard { .. }
        | AdditionalCostDefinition::ExileTopCardOfYourGraveyard
        | AdditionalCostDefinition::ExileTopTypedCardOfYourGraveyard(_)
        | AdditionalCostDefinition::ExileTopColoredCardsFromYourGraveyard { .. }
        | AdditionalCostDefinition::GraveyardCardsToLibraryBottom { .. }
        | AdditionalCostDefinition::SacrificeGrantingObject
        | AdditionalCostDefinition::UnattachGrantingObject
        | AdditionalCostDefinition::TapGrantingObject
        | AdditionalCostDefinition::ExileGrantingObject
        | AdditionalCostDefinition::PutHandCardOnLibraryTop
        | AdditionalCostDefinition::PutOpponentExiledCardIntoGraveyard
        | AdditionalCostDefinition::PutExiledWithSourceIntoGraveyard { .. }
        | AdditionalCostDefinition::CollectEvidence(_)
        | AdditionalCostDefinition::RemoveCounters { .. }
        | AdditionalCostDefinition::RemoveSourceCounters { .. }
        | AdditionalCostDefinition::Behold { .. }
        | AdditionalCostDefinition::CraftMaterials(_)
        | AdditionalCostDefinition::RevealSourceReturnUnblockedAttacker
        | AdditionalCostDefinition::ReturnUnblockedAttacker
        | AdditionalCostDefinition::SacrificeArtifactEnchantmentOrToken
        | AdditionalCostDefinition::SacrificeCreaturePowerAtLeast(_)
        | AdditionalCostDefinition::SacrificePermanentWithManaValue { .. }
        | AdditionalCostDefinition::SacrificePermanentOrPayMana { .. }
        | AdditionalCostDefinition::SacrificePermanentOrPay { .. }
        | AdditionalCostDefinition::SacrificeAnyNumber(_)
        | AdditionalCostDefinition::EachOtherPlayerGainsLife(_)
        | AdditionalCostDefinition::DiscardHand
        | AdditionalCostDefinition::Alternatives { .. }
        | AdditionalCostDefinition::RemoveCountersExact { .. }
        | AdditionalCostDefinition::TapAttachedPermanent
        | AdditionalCostDefinition::ExileXCardsFromYourGraveyard
        | AdditionalCostDefinition::BlightX
        | AdditionalCostDefinition::DiscardXCards(_)
        | AdditionalCostDefinition::Counted { .. }
        | AdditionalCostDefinition::ExileCardsFromSingleGraveyard { .. }
        | AdditionalCostDefinition::UntapPermanentCount { .. }
        | AdditionalCostDefinition::TapCreaturesTotalPower { .. }
        | AdditionalCostDefinition::DiscardLastCardDrawnThisTurn
        | AdditionalCostDefinition::GainLife { .. } => return None,
    }
    Some(())
}

pub(super) fn satisfied(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
    costs: &[AdditionalCostDefinition],
    choices: &StackChoices,
) -> bool {
    list(costs).is_some_and(|list| {
        choices.ordered_objects.len() == list.slots.len()
            && prefix_is_legal(engine, player, subject, &list, choices)
            && list.costs.iter().all(|cost| {
                !matches!(cost, AdditionalCostDefinition::RemoveAnyCounters { .. })
                    || super::any_counters::satisfied(
                        engine,
                        player,
                        subject,
                        cost,
                        choices.counter_picks(),
                    )
            })
    })
}

/// Whether the chosen objects can still be completed to a payment.
pub(super) fn has_completion(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
    costs: &[AdditionalCostDefinition],
    choices: &StackChoices,
) -> bool {
    list(costs).is_some_and(|list| prefix_is_legal(engine, player, subject, &list, choices))
}

/// Pay the chosen prefix and the components without objects. The caller
/// validates completeness.
#[allow(
    clippy::too_many_arguments,
    reason = "Payment keeps the canonical planner's explicit inputs"
)]
pub(super) fn plan(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
    costs: &[AdditionalCostDefinition],
    choices: &StackChoices,
    objects: &[ObjectReference],
    preceding_mutations: &[MagicEventKind],
    mutations: &mut Vec<MagicEventKind>,
    random_discards: &mut Vec<crate::game::random_discard::RandomDiscardInstruction>,
    context: &mut sacrifice::PlanContext<'_>,
) -> Option<()> {
    let list = list(costs)?;
    if costs.iter().any(|cost| {
        matches!(
            cost,
            AdditionalCostDefinition::ExileTopColoredCardsFromYourGraveyard { .. }
        )
    }) {
        Matched::new(engine, player, subject, &list, choices)?;
    }
    let mut planned = choices.clone();
    planned.ordered_objects = objects.to_vec();
    let matched = Matched::new(engine, player, subject, &list, &planned)?;
    let mut moving = None;
    for (position, reference) in objects.iter().enumerate() {
        let ObjectReference::Live(object) = reference else {
            return None;
        };
        let object = *object;
        let part = *list.slots.get(*matched.slot_of.get(&object)?)?;
        let cost = &costs[part];
        let Some(request) = departure(engine, cost, object)? else {
            stay(
                engine,
                player,
                subject,
                cost,
                reference,
                preceding_mutations,
                mutations,
            )?;
            moving = None;
            continue;
        };
        let prior_moves = context.requests.iter().map(Vec::len).sum::<usize>();
        let index = engine
            .state
            .last_known
            .len()
            .checked_add(context.preceding_zone_changes)?
            .checked_add(prior_moves)?;
        // The objects of one part of a cost are one event (rule 603.2c).
        match context.requests.last_mut() {
            Some(batch) if moving == Some(part) => batch.push(request),
            Some(_) | None => context.requests.push(vec![request]),
        }
        moving = Some(part);
        context.locked_choices.ordered_objects[position] =
            ObjectReference::LastKnown(LastKnownId::from_index(u32::try_from(index).ok()?));
    }
    for (part, cost) in list.parts.iter().zip(costs) {
        if !matches!(part, CostListPart::Objects { .. }) {
            resource_mutations(
                engine,
                player,
                subject,
                cost,
                choices,
                preceding_mutations,
                mutations,
                random_discards,
            )?;
        }
    }
    Some(())
}

/// The zone change that pays one slot. The inner `None` is a component whose
/// object stays.
#[allow(
    clippy::option_option,
    reason = "The outer value is a failed payment, the inner one an object that stays"
)]
fn departure(
    engine: &MagicEngine,
    cost: &AdditionalCostDefinition,
    object: ObjectId,
) -> Option<Option<crate::state::ZoneChangeRequest>> {
    let owner = engine.owner(object)?;
    let request = match cost {
        AdditionalCostDefinition::SacrificePermanent(_)
        | AdditionalCostDefinition::SacrificeAnotherPermanent(_)
        | AdditionalCostDefinition::SacrificeTokenSubtype(_)
        | AdditionalCostDefinition::SacrificeAttachedCreature
        | AdditionalCostDefinition::SacrificeCreaturePowerAtLeast(_)
        | AdditionalCostDefinition::SacrificePermanents { .. } => engine
            .additional_cost_move(object, owner)
            .with_reason(ZoneMoveReason::Sacrifice),
        AdditionalCostDefinition::DiscardChosenCard
        | AdditionalCostDefinition::DiscardCard { .. }
        | AdditionalCostDefinition::DiscardPermanentsOfType { .. }
        | AdditionalCostDefinition::DiscardMatching { .. } => engine
            .additional_cost_move(object, owner)
            .with_reason(ZoneMoveReason::Discard(DiscardCause::Cost)),
        AdditionalCostDefinition::ReturnPermanentsToHand { .. } => {
            engine.additional_cost_return_move(object, owner)
        }
        AdditionalCostDefinition::ExilePermanent(_)
        | AdditionalCostDefinition::ExileCardFromHand { .. }
        | AdditionalCostDefinition::ExileCardsFromYourGraveyard { .. }
        | AdditionalCostDefinition::ExileTopCardOfYourGraveyard
        | AdditionalCostDefinition::ExileTopTypedCardOfYourGraveyard(_)
        | AdditionalCostDefinition::ExileTopColoredCardsFromYourGraveyard { .. } => {
            engine.additional_cost_exile_move(object)
        }
        AdditionalCostDefinition::GraveyardCardsToLibraryBottom { .. } => {
            engine.library_bottom_cost_move(object, owner)
        }
        // A reveal or a grantor is the only part of its cost.
        AdditionalCostDefinition::RevealCardsFromHand { .. }
        | AdditionalCostDefinition::SacrificeGrantingObject
        | AdditionalCostDefinition::UnattachGrantingObject
        | AdditionalCostDefinition::TapGrantingObject
        | AdditionalCostDefinition::ExileGrantingObject
        | AdditionalCostDefinition::PutHandCardOnLibraryTop
        | AdditionalCostDefinition::PayLife(_)
        | AdditionalCostDefinition::PayPlayerCounters { .. }
        | AdditionalCostDefinition::DiscardRandomCards(_)
        | AdditionalCostDefinition::ExertSource
        | AdditionalCostDefinition::PutSourceCounters { .. }
        | AdditionalCostDefinition::ForecastReveal { .. }
        | AdditionalCostDefinition::Flash(_)
        | AdditionalCostDefinition::Waterbend(_)
        | AdditionalCostDefinition::CollectEvidence(_)
        | AdditionalCostDefinition::RemoveCounters { .. }
        | AdditionalCostDefinition::RemoveSourceCounters { .. }
        | AdditionalCostDefinition::Behold { .. }
        | AdditionalCostDefinition::CraftMaterials(_)
        | AdditionalCostDefinition::RevealSourceReturnUnblockedAttacker
        | AdditionalCostDefinition::ReturnUnblockedAttacker
        | AdditionalCostDefinition::SacrificeArtifactEnchantmentOrToken
        | AdditionalCostDefinition::SacrificePermanentWithManaValue { .. }
        | AdditionalCostDefinition::SacrificePermanentOrPayMana { .. }
        | AdditionalCostDefinition::SacrificePermanentOrPay { .. }
        | AdditionalCostDefinition::SacrificeAnyNumber(_)
        | AdditionalCostDefinition::EachOtherPlayerGainsLife(_)
        | AdditionalCostDefinition::DiscardHand
        | AdditionalCostDefinition::MoveLibraryTop { .. }
        | AdditionalCostDefinition::Alternatives { .. }
        | AdditionalCostDefinition::RemoveCountersExact { .. }
        | AdditionalCostDefinition::RemoveAnyCounters { .. }
        | AdditionalCostDefinition::TapAttachedPermanent
        | AdditionalCostDefinition::ExileXCardsFromYourGraveyard
        | AdditionalCostDefinition::BlightX
        | AdditionalCostDefinition::DiscardXCards(_)
        | AdditionalCostDefinition::Counted { .. }
        | AdditionalCostDefinition::ExileCardsFromSingleGraveyard { .. }
        | AdditionalCostDefinition::UntapPermanentCount { .. }
        | AdditionalCostDefinition::TapCreaturesTotalPower { .. }
        | AdditionalCostDefinition::DiscardLastCardDrawnThisTurn
        | AdditionalCostDefinition::GainLife { .. } => return None,
        // The card goes to the graveyard of its owner.
        AdditionalCostDefinition::PutOpponentExiledCardIntoGraveyard
        | AdditionalCostDefinition::PutExiledWithSourceIntoGraveyard { .. } => {
            engine.additional_cost_move(object, owner)
        }
        AdditionalCostDefinition::TapPermanent(_)
        | AdditionalCostDefinition::TapPermanentCount { .. }
        | AdditionalCostDefinition::Blight(_) => return Some(None),
    };
    Some(Some(request))
}

/// Pay a slot whose object stays on the battlefield.
fn stay(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
    cost: &AdditionalCostDefinition,
    reference: &ObjectReference,
    preceding_mutations: &[MagicEventKind],
    mutations: &mut Vec<MagicEventKind>,
) -> Option<()> {
    let objects = std::slice::from_ref(reference);
    let mut prior = preceding_mutations.to_vec();
    prior.extend(mutations.iter().cloned());
    match cost {
        AdditionalCostDefinition::Blight(amount) => {
            super::keyword_action_blight::plan(engine, player, *amount, objects, mutations)
        }
        AdditionalCostDefinition::TapPermanent(predicate)
        | AdditionalCostDefinition::TapPermanentCount { predicate, .. } => engine
            .append_tap_permanent_count_mutations(
                player, subject, predicate, objects, &prior, mutations,
            ),
        AdditionalCostDefinition::PayLife(_)
        | AdditionalCostDefinition::PayPlayerCounters { .. }
        | AdditionalCostDefinition::DiscardRandomCards(_)
        | AdditionalCostDefinition::ExertSource
        | AdditionalCostDefinition::PutSourceCounters { .. }
        | AdditionalCostDefinition::ForecastReveal { .. }
        | AdditionalCostDefinition::Flash(_)
        | AdditionalCostDefinition::Waterbend(_)
        | AdditionalCostDefinition::CollectEvidence(_)
        | AdditionalCostDefinition::RemoveCounters { .. }
        | AdditionalCostDefinition::RemoveSourceCounters { .. }
        | AdditionalCostDefinition::Behold { .. }
        | AdditionalCostDefinition::CraftMaterials(_)
        | AdditionalCostDefinition::RevealSourceReturnUnblockedAttacker
        | AdditionalCostDefinition::ReturnUnblockedAttacker
        | AdditionalCostDefinition::SacrificeArtifactEnchantmentOrToken
        | AdditionalCostDefinition::SacrificeCreaturePowerAtLeast(_)
        | AdditionalCostDefinition::SacrificePermanentWithManaValue { .. }
        | AdditionalCostDefinition::SacrificePermanentOrPayMana { .. }
        | AdditionalCostDefinition::SacrificePermanentOrPay { .. }
        | AdditionalCostDefinition::SacrificeAnyNumber(_)
        | AdditionalCostDefinition::EachOtherPlayerGainsLife(_)
        | AdditionalCostDefinition::DiscardHand
        | AdditionalCostDefinition::MoveLibraryTop { .. }
        | AdditionalCostDefinition::Alternatives { .. }
        | AdditionalCostDefinition::RemoveCountersExact { .. }
        | AdditionalCostDefinition::RemoveAnyCounters { .. }
        | AdditionalCostDefinition::TapAttachedPermanent
        | AdditionalCostDefinition::ExileXCardsFromYourGraveyard
        | AdditionalCostDefinition::BlightX
        | AdditionalCostDefinition::DiscardXCards(_)
        | AdditionalCostDefinition::Counted { .. }
        | AdditionalCostDefinition::ExileCardsFromSingleGraveyard { .. }
        | AdditionalCostDefinition::UntapPermanentCount { .. }
        | AdditionalCostDefinition::TapCreaturesTotalPower { .. }
        | AdditionalCostDefinition::DiscardLastCardDrawnThisTurn
        | AdditionalCostDefinition::GainLife { .. }
        | AdditionalCostDefinition::SacrificePermanent(_)
        | AdditionalCostDefinition::SacrificeAnotherPermanent(_)
        | AdditionalCostDefinition::SacrificeTokenSubtype(_)
        | AdditionalCostDefinition::SacrificeAttachedCreature
        | AdditionalCostDefinition::SacrificePermanents { .. }
        | AdditionalCostDefinition::DiscardChosenCard
        | AdditionalCostDefinition::DiscardCard { .. }
        | AdditionalCostDefinition::DiscardPermanentsOfType { .. }
        | AdditionalCostDefinition::DiscardMatching { .. }
        | AdditionalCostDefinition::ReturnPermanentsToHand { .. }
        | AdditionalCostDefinition::ExilePermanent(_)
        | AdditionalCostDefinition::ExileCardFromHand { .. }
        | AdditionalCostDefinition::RevealCardsFromHand { .. }
        | AdditionalCostDefinition::ExileCardsFromYourGraveyard { .. }
        | AdditionalCostDefinition::ExileTopCardOfYourGraveyard
        | AdditionalCostDefinition::ExileTopTypedCardOfYourGraveyard(_)
        | AdditionalCostDefinition::ExileTopColoredCardsFromYourGraveyard { .. }
        | AdditionalCostDefinition::GraveyardCardsToLibraryBottom { .. }
        | AdditionalCostDefinition::SacrificeGrantingObject
        | AdditionalCostDefinition::UnattachGrantingObject
        | AdditionalCostDefinition::TapGrantingObject
        | AdditionalCostDefinition::ExileGrantingObject
        | AdditionalCostDefinition::PutHandCardOnLibraryTop
        | AdditionalCostDefinition::PutOpponentExiledCardIntoGraveyard
        | AdditionalCostDefinition::PutExiledWithSourceIntoGraveyard { .. } => None,
    }
}

#[cfg(test)]
mod ordered_colored_cost_tests {
    use super::ordered_slot_prefix;

    #[test]
    fn deterministic_component_accepts_only_an_ordered_prefix() {
        let slots = [1, 3, 4];
        assert!(ordered_slot_prefix(&slots, &[]));
        assert!(ordered_slot_prefix(&slots, &[1]));
        assert!(ordered_slot_prefix(&slots, &[1, 3]));
        assert!(ordered_slot_prefix(&slots, &[1, 3, 4]));
        assert!(!ordered_slot_prefix(&slots, &[3]));
        assert!(!ordered_slot_prefix(&slots, &[1, 4]));
        assert!(!ordered_slot_prefix(&slots, &[3, 1]));
        assert!(!ordered_slot_prefix(&slots, &[1, 3, 4, 4]));
    }
}
