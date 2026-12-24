//! A counted cost takes one object or counter a number of times that the
//! announced X fixes (rules 107.3a and 601.2b). The number replaces the
//! printed count before anything is paid, so every payment, offer and record
//! of the ordinary counted form serves it. "Every one" and "as many as the
//! payer chooses" are the same X with other bounds.
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_content_magic::{
    AdditionalCostDefinition, CostAmount, CostListPart, MAXIMUM_COST_LIST_OBJECTS, NumberExpr,
    cost_list_part,
};

use super::{ChosenXCostRange, MagicEngine, PlayerId, StackChoices, ZoneKind};
use crate::game::in_flight::InFlightSubject;
use crate::state::{GameInt, VariableId};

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
    let value = choices.variables.get(&VariableId(0))?.get();
    let count = u16::try_from(value).ok()?;
    let mut expanded = Vec::with_capacity(costs.len());
    for cost in costs.drain(..) {
        if let AdditionalCostDefinition::Counted { each, amount, .. } = &cost {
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
    let mut available = if let AdditionalCostDefinition::RemoveSourceCounters { counter, .. } = one
    {
        super::source_counters::maximum(engine, player, subject, counter)?
    } else if matches!(one, AdditionalCostDefinition::PayLife(_)) {
        engine.player(player)?.life.get().max(0)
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
                    | CostListPart::Mana,
                )
                | None => None,
            })
            .sum();
        available = available.min(i64::try_from(MAXIMUM_COST_LIST_OBJECTS - others).ok()?);
    }
    let (minimum, maximum) = match amount {
        CostAmount::ChosenX => (0, available),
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
        .is_some_and(|(_, _, reduces)| reduces > 0)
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
    let value = choices.variables.get(&VariableId(0))?.get();
    let ability = engine.ability_for_subject(subject)?;
    let (_, _, reduces) = counted(&ability.additional_costs)?;
    u32::try_from(value)
        .ok()?
        .checked_mul(u32::from(reduces))
        .filter(|amount| *amount > 0)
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
