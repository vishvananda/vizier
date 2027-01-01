//! A counted cost takes one object or counter a number of times that the
//! announced X fixes (rules 107.3a and 601.2b). The number replaces the
//! printed count before anything is paid, so every payment, offer and record
//! of the ordinary counted form serves it. "Every one" and "as many as the
//! payer chooses" are the same X with other bounds.
#![forbid(clippy::wildcard_enum_match_arm)]

use std::borrow::Cow;

use vizier_content_magic::{
    AdditionalCostDefinition, CostAmount, CostListPart, MAXIMUM_COST_LIST_OBJECTS, NumberExpr,
    cost_list_part,
};

use super::{CheckedI64, ChosenXCostRange, MagicEngine, PlayerId, StackChoices, ZoneKind};
use crate::game::PendingVariable;
use crate::game::in_flight::InFlightSubject;
use crate::state::{GameInt, VariableId};

/// The variable that states the number of a counted cost: X, or Y where the
/// mana cost has its own {X}.
const fn variable(amount: CostAmount) -> VariableId {
    match amount {
        CostAmount::AnyNumberBesideX => VariableId(1),
        CostAmount::ChosenX
        | CostAmount::All
        | CostAmount::HalfLife
        | CostAmount::Chosen { .. }
        | CostAmount::Optional => VariableId(0),
    }
}

/// The number that the announcements state for a counted cost. `None` while
/// it is not announced; a number beside X that no one announced is zero.
fn announced(amount: CostAmount, choices: &StackChoices) -> Option<i64> {
    let value = choices.variables.get(&variable(amount));
    let value = value.copied().map(GameInt::get);
    // The same bound applies to expansion and to the mana quote, including
    // when an independent root reads the recorded announcement.
    if amount == CostAmount::Optional {
        return value.filter(|count| (0..=1).contains(count));
    }
    value.or((amount == CostAmount::AnyNumberBesideX).then_some(0))
}

/// Puts the announced number in place of each counted cost. A number of zero
/// drops the part (rule 118.5). `None` while X is not announced. After the
/// objects moved, the record of the payment keeps the number.
pub(in crate::game) fn expand(
    costs: &mut Vec<AdditionalCostDefinition>,
    choices: &StackChoices,
) -> Option<()> {
    if !costs
        .iter()
        .any(|cost| matches!(cost, AdditionalCostDefinition::Counted { .. }))
    {
        return Some(());
    }
    let mut expanded = Vec::with_capacity(costs.len());
    for cost in costs.drain(..) {
        if let AdditionalCostDefinition::Counted { each, amount, .. } = &cost {
            let count = u16::try_from(announced(*amount, choices)?).ok()?;
            if *amount == CostAmount::Optional {
                if count > 0 {
                    expanded.push(each.as_ref().clone());
                }
            } else if count > 0 {
                expanded.push(each.with_count(count)?);
            }
        } else {
            expanded.push(cost);
        }
    }
    *costs = expanded;
    Some(())
}

/// The counted part of a cost list. A list holds at most one, because one X
/// is announced.
fn counted(
    costs: &[AdditionalCostDefinition],
) -> Option<(&AdditionalCostDefinition, CostAmount, u16)> {
    let mut parts = costs.iter().filter_map(|cost| {
        if let AdditionalCostDefinition::Counted {
            each,
            amount,
            reduces,
        } = cost
        {
            Some((each.as_ref(), *amount, *reduces))
        } else {
            None
        }
    });
    let part = parts.next()?;
    parts.next().is_none().then_some(part)
}

/// The threshold and generic reduction for a single evidence election.
/// Other counted parts use their ordinary number prompt.
pub(in crate::game) fn evidence_reduction(
    engine: &MagicEngine,
    subject: InFlightSubject,
) -> Option<(u16, u16)> {
    let costs = &engine.ability_for_subject(subject)?.additional_costs;
    let (each, amount, reduces) = counted(costs)?;
    if amount != CostAmount::Optional || reduces == 0 {
        return None;
    }
    let AdditionalCostDefinition::CollectEvidence(
        vizier_content_magic::EvidenceRequirement::Fixed(threshold),
    ) = each
    else {
        return None;
    };
    Some((*threshold, reduces))
}

/// The values of X that a counted cost allows. One pass over the zone that
/// holds its objects. `None` when the list has no counted part.
pub(in crate::game) fn range(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
    costs: &[AdditionalCostDefinition],
) -> Option<ChosenXCostRange> {
    let (each, amount, _) = counted(costs)?;
    if amount == CostAmount::Optional {
        return Some(ChosenXCostRange {
            minimum: 0,
            maximum: i64::from(payable_once(engine, player, subject, each)?),
            values: None,
        });
    }
    let one = each.with_count(1)?;
    let mut available = if matches!(one, AdditionalCostDefinition::Waterbend(_)) {
        // An upper bound: the reader of X keeps the values that are payable.
        let helpers = super::super::payment::waterbend::helper_count(engine, player);
        engine
            .mana_available_for_x(player, subject)
            .ok()?
            .saturating_add(i64::try_from(helpers).ok()?)
    } else if let AdditionalCostDefinition::RemoveSourceCounters { counter, .. } = one {
        super::source_counters::maximum(engine, player, subject, counter)?
    } else if matches!(one, AdditionalCostDefinition::RemoveCountersExact { .. }) {
        super::counter_removal::maximum(engine, player, &one)?
    } else if matches!(one, AdditionalCostDefinition::PayLife(_)) {
        engine.player(player)?.life.get().max(0)
    } else if let AdditionalCostDefinition::PayPlayerCounters { counter, .. } = one {
        let kind = crate::game::source_counter::kind_id(counter);
        let counters = &engine.player(player)?.counters;
        counters.get(&kind).map_or(0, |count| count.get())
    } else {
        i64::try_from(objects(engine, player, subject, &one)?).ok()?
    };
    // A list fills its slots together, and the number of slots is bounded.
    // Life and counters fill no slot.
    if costs.len() > 1 && matches!(cost_list_part(&one), Some(CostListPart::Objects { .. })) {
        let others: usize = costs
            .iter()
            .filter_map(|cost| match cost_list_part(cost) {
                Some(CostListPart::Objects { count, .. })
                    if !matches!(cost, AdditionalCostDefinition::Counted { .. }) =>
                {
                    Some(count)
                }
                Some(
                    CostListPart::Objects { .. }
                    | CostListPart::Life
                    | CostListPart::Energy
                    | CostListPart::RandomDiscard
                    | CostListPart::Exert
                    | CostListPart::SourceCounterPlacement
                    | CostListPart::SourceReveal
                    | CostListPart::LibraryTop
                    | CostListPart::Mana
                    | CostListPart::Counters,
                )
                | None => None,
            })
            .sum();
        available = available.min(i64::try_from(MAXIMUM_COST_LIST_OBJECTS - others).ok()?);
    } else if matches!(one, AdditionalCostDefinition::ExileCardFromHand { .. }) {
        available = available.min(i64::try_from(MAXIMUM_COST_LIST_OBJECTS).ok()?);
    }
    let (minimum, maximum) = match amount {
        // A number beside X bounds Y and not X; see `beside_x`.
        CostAmount::ChosenX | CostAmount::AnyNumberBesideX => (0, available),
        CostAmount::All => (available, available),
        CostAmount::HalfLife => {
            let half = available - available / 2;
            (half, half)
        }
        CostAmount::Chosen { least, most } => (
            i64::from(least),
            most.map_or(available, |most| available.min(i64::from(most))),
        ),
        // Read above: the part keeps its printed count.
        CostAmount::Optional => return None,
    };
    Some(ChosenXCostRange {
        minimum,
        maximum,
        values: None,
    })
}

/// Whether the payer can take an optional part now.
fn payable_once(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
    each: &AdditionalCostDefinition,
) -> Option<bool> {
    if let AdditionalCostDefinition::PayLife(NumberExpr::Constant(life)) = each {
        return Some(engine.player(player)?.life.get() >= *life);
    }
    if let Some(CostListPart::Objects { count, .. }) = cost_list_part(each) {
        return Some(objects(engine, player, subject, each)? >= count);
    }
    let mut paid = StackChoices::default();
    paid.variables.insert(VariableId(0), GameInt::new(1));
    Some(engine.additional_costs_have_completion(player, subject, &paid))
}

/// Whether a larger number of the subject's counted cost makes it cheaper.
pub(in crate::game) fn reduces(engine: &MagicEngine, subject: InFlightSubject) -> bool {
    engine
        .ability_for_subject(subject)
        .and_then(|ability| counted(&ability.additional_costs))
        .is_some_and(|(_, amount, reduces)| reduces > 0 && amount != CostAmount::AnyNumberBesideX)
}

/// The Y of a counted cost beside the {X} of the mana cost: any number up to
/// the objects that the payer has now. One pass over their zone.
pub(in crate::game) fn beside_x(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
) -> Option<PendingVariable> {
    let ability = engine.ability_for_subject(subject)?;
    let (_, amount, _) = counted(&ability.additional_costs)?;
    if amount != CostAmount::AnyNumberBesideX {
        return None;
    }
    let maximum = range(engine, player, subject, &ability.additional_costs)?.maximum;
    Some(PendingVariable::interval(
        VariableId(1),
        CheckedI64::ZERO,
        CheckedI64::new(maximum),
    ))
}

/// The least and the greatest payable number of a cost that gets cheaper as
/// the number grows. It asks for a payment a logarithmic number of times. The
/// greatest number can be unpayable when the counted objects also make mana,
/// so it steps down from the maximum in doubling steps.
pub(in crate::game) fn payable_bounds(
    minimum: i64,
    maximum: i64,
    payable: impl Fn(i64) -> bool,
) -> Option<(i64, i64)> {
    let mut last = maximum;
    let mut step = 1;
    while !payable(last) {
        if last == minimum {
            return None;
        }
        last = maximum.saturating_sub(step).max(minimum);
        step = step.saturating_mul(2);
    }
    let (mut low, mut high) = (minimum, last);
    while low < high {
        let middle = low + (high - low) / 2;
        if payable(middle) {
            high = middle;
        } else {
            low = middle + 1;
        }
    }
    Some((low, last))
}

/// The generic mana that the announced number of the subject's counted cost
/// takes off its total cost (rule 601.2f).
pub(in crate::game) fn reduction(
    engine: &MagicEngine,
    subject: InFlightSubject,
    choices: &StackChoices,
) -> Option<u32> {
    let ability = engine.ability_for_subject(subject)?;
    let (_, amount, reduces) = counted(&ability.additional_costs)?;
    let value = announced(amount, choices)?;
    u32::try_from(value)
        .ok()?
        .checked_mul(u32::from(reduces))
        .filter(|amount| *amount > 0)
}

/// The numbers a subject announces together. Y can count a cost beside
/// X or the multikicker elections that determine the target count.
pub(in crate::game) fn with_beside_x(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
    x: PendingVariable,
) -> Vec<PendingVariable> {
    let second = beside_x(engine, player, subject)
        .or_else(|| crate::game::kicker_variable::repetitions(engine, player, subject, &x));
    let mut variables = vec![x];
    variables.extend(second);
    variables
}

/// The choices without the Y of a counted cost beside X, which no mana cost
/// reads. The checks of X see the other numbers only.
pub(in crate::game) fn without_beside_x<'a>(
    engine: &MagicEngine,
    subject: InFlightSubject,
    choices: &'a StackChoices,
) -> Cow<'a, StackChoices> {
    let apart = engine
        .ability_for_subject(subject)
        .and_then(|ability| counted(&ability.additional_costs))
        .is_some_and(|(_, amount, _)| amount == CostAmount::AnyNumberBesideX);
    let stated = choices.variables.get(&VariableId(1));
    if !apart || stated.is_none_or(|value| *value < CheckedI64::ZERO) {
        return Cow::Borrowed(choices);
    }
    let mut rest = choices.clone();
    rest.variables.remove(&VariableId(1));
    Cow::Owned(rest)
}

/// How many objects the one-object form accepts now.
fn objects(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
    one: &AdditionalCostDefinition,
) -> Option<usize> {
    if let AdditionalCostDefinition::RevealCardsFromHand { card, .. } = one {
        let hand = engine.location(ZoneKind::Hand, Some(player));
        return Some(
            engine
                .objects_in(hand)
                .iter()
                .filter(|object| engine.revealed_cost_matches(player, subject, *card, **object))
                .count(),
        );
    }
    // The game takes the cards, and never the spell that is being paid for.
    if matches!(one, AdditionalCostDefinition::DiscardRandomCards(_)) {
        let hand = engine.location(ZoneKind::Hand, Some(player));
        let held = engine.objects_in(hand).iter();
        return Some(held.filter(|card| **card != subject.object()).count());
    }
    let Some(CostListPart::Objects { act, .. }) = cost_list_part(one) else {
        return None;
    };
    let choices = StackChoices::default();
    let zone = super::composite::zone_of(act);
    let location = engine.location(zone, (zone != ZoneKind::Battlefield).then_some(player));
    Some(
        engine
            .objects_in(location)
            .iter()
            .filter(|object| {
                super::composite::accepts(engine, player, subject, one, **object, &choices)
            })
            .count(),
    )
}
