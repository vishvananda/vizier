//! Floating mana a payment spends: only what the payer chose.
//!
//! The payer pays a cost with mana from their pool, and which mana is theirs
//! to choose (601.2g-h). A payment used to take floating mana by the pool's
//! order, so a generic cost could take the red a later spell needed while
//! colorless floated, and one unit could not be split between two spells by
//! intent. The payer now names floating mana one mana at a time -- an index
//! into the pool, repeated for each mana taken from that unit -- and a
//! payment spends exactly that, with what its sources make.
//!
//! Choosing for the payer is a convenience the payer asks for: auto-pay
//! takes floating mana before tapping anything, the least flexible first, by
//! what the mana is and never by where it sits in the pool.

use crate::state::{ManaKind, ManaRequirement, ManaUnit};

use super::mana::{ManaSpendKind, ManaSpendPermissions, UnlimitedMana};

/// One floating mana a payment may spend and has not chosen: part of the
/// unit at `unit` in the payer's pool.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VisibleFloatingManaOffer {
    pub id: u64,
    pub unit: u32,
    pub kind: ManaKind,
    pub snow: bool,
    pub restriction: String,
    pub source: Option<u64>,
}

/// A pool split by what a payment chose: the chosen mana, one unit for each
/// unit it took from with the amount taken, in pool order; and the rest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Floating {
    pub chosen: Vec<ManaUnit>,
    pub kept: Vec<ManaUnit>,
}

/// Splits `pool` by the chosen mana `spent`; `None` when a choice names a
/// unit the pool does not hold, or more mana than a unit has.
#[inline]
pub(super) fn split(pool: &[ManaUnit], spent: &[u32]) -> Option<Floating> {
    if pool.is_empty() && spent.is_empty() {
        return Some(Floating {
            chosen: Vec::new(),
            kept: Vec::new(),
        });
    }
    split_nonempty(pool, spent)
}

#[inline(never)]
fn split_nonempty(pool: &[ManaUnit], spent: &[u32]) -> Option<Floating> {
    let mut taken = vec![0_i64; pool.len()];
    for unit in spent {
        let index = usize::try_from(*unit).ok()?;
        let count = taken.get_mut(index)?;
        *count = count.checked_add(1)?;
        if *count > pool[index].amount.get() {
            return None;
        }
    }
    let mut chosen = Vec::new();
    let mut kept = Vec::new();
    for (unit, taken) in pool.iter().zip(taken) {
        if taken > 0 {
            let mut part = unit.clone();
            part.amount = taken.into();
            chosen.push(part);
        }
        let left = unit.amount.get() - taken;
        if left > 0 {
            let mut rest = unit.clone();
            rest.amount = left.into();
            kept.push(rest);
        }
    }
    Some(Floating { chosen, kept })
}

pub(super) fn assignments_allowed(
    choice: &super::ManaPaymentChoice,
    cursor: &super::in_flight::InFlightAction,
) -> bool {
    use super::ManaPaymentChoice;
    use super::in_flight::InFlightSubject;
    if let ManaPaymentChoice::Pay(selection)
    | ManaPaymentChoice::Contribute {
        payment: selection, ..
    } = choice
        && !selection.floating_assignments.is_empty()
    {
        return matches!(choice, ManaPaymentChoice::Pay(_))
            && matches!(
                cursor.subject,
                InFlightSubject::Cast(_) | InFlightSubject::CastBack(_)
            )
            && cursor.assist.is_none();
    }
    true
}

/// Floated mana committed to spell components is held aside while any
/// selected mana abilities pay their own activation costs.
pub(super) struct ReservedFloating {
    pub available: Vec<ManaUnit>,
    pub held: Vec<(usize, ManaUnit)>,
}

pub(super) fn reserve(
    pool: &[ManaUnit],
    spent: &[u32],
    selected: &[u32],
    assignments: &[super::FloatingManaAssignment],
) -> Option<ReservedFloating> {
    let (prior, picks) = spent.split_at_checked(spent.len().checked_sub(selected.len())?)?;
    if picks != selected {
        return None;
    }
    let mut used = vec![false; picks.len()];
    let mut held = Vec::with_capacity(assignments.len());
    for assignment in assignments {
        let pick = usize::try_from(assignment.pick).ok()?;
        if std::mem::replace(used.get_mut(pick)?, true) {
            return None;
        }
        let mut mana = pool.get(usize::try_from(picks[pick]).ok()?)?.clone();
        mana.amount = 1.into();
        held.push((usize::try_from(assignment.requirement.0).ok()?, mana));
    }
    let unassigned = prior
        .iter()
        .copied()
        .chain(
            picks
                .iter()
                .zip(used)
                .filter_map(|(unit, used)| (!used).then_some(*unit)),
        )
        .collect::<Vec<_>>();
    let available = split(pool, &unassigned)?.chosen;
    Some(ReservedFloating { available, held })
}

/// Whether every chosen mana pays part of `requirements`: a payer may not
/// choose mana the cost has no use for, so none of it is left over to be
/// returned by some order.
pub(super) fn applies_in_full(
    chosen: &[ManaUnit],
    requirements: &[ManaRequirement],
    spend_kind: &ManaSpendKind,
    permissions: &ManaSpendPermissions,
    unlimited: UnlimitedMana,
) -> bool {
    let Some(allocation) =
        super::mana::allocate_mana(chosen, requirements, spend_kind, permissions, unlimited)
    else {
        return false;
    };
    chosen.iter().enumerate().all(|(index, unit)| {
        allocation.paid.iter().map(|paid| paid[index]).sum::<i64>() == unit.amount.get()
    })
}

/// How much less flexible a unit is than another, for auto-pay: restricted
/// mana first, since it can pay less; colorless before a color, which can
/// pay colored costs too; mana without snow first; then the pool's order,
/// which only decides between units the rules cannot tell apart for this
/// payment.
fn flexibility(unit: &ManaUnit) -> (bool, bool, bool) {
    (
        !unit.is_restricted() && unit.cast_only.is_none(),
        unit.kind != ManaKind::Colorless,
        unit.snow,
    )
}

/// Auto-pay's choice of floating mana: `spent`, then as much of what the
/// chosen mana leaves of `requirements` as the rest of the pool pays, the
/// least flexible mana first.
pub(super) fn auto_choice(
    pool: &[ManaUnit],
    spent: &[u32],
    requirements: &[ManaRequirement],
    spend_kind: &ManaSpendKind,
    permissions: &ManaSpendPermissions,
    unlimited: UnlimitedMana,
) -> Option<Vec<u32>> {
    let floating = split(pool, spent)?;
    let remaining = super::mana::remaining_requirements(
        &floating.chosen,
        requirements,
        spend_kind,
        permissions,
        unlimited,
    );
    let mut taken = vec![0_i64; pool.len()];
    for unit in spent {
        taken[usize::try_from(*unit).ok()?] += 1;
    }
    let mut order: Vec<usize> = (0..pool.len())
        .filter(|index| pool[*index].amount.get() > taken[*index])
        .collect();
    order.sort_by_key(|index| flexibility(&pool[*index]));
    let candidates: Vec<ManaUnit> = order
        .iter()
        .map(|index| {
            let mut unit = pool[*index].clone();
            unit.amount = (unit.amount.get() - taken[*index]).into();
            unit
        })
        .collect();
    let allocation =
        super::mana::allocate_mana(&candidates, &remaining, spend_kind, permissions, unlimited)?;
    let mut choice = spent.to_vec();
    for (position, index) in order.iter().enumerate() {
        let paid: i64 = allocation.paid.iter().map(|paid| paid[position]).sum();
        let unit = u32::try_from(*index).ok()?;
        choice.extend(std::iter::repeat_n(unit, usize::try_from(paid).ok()?));
    }
    Some(choice)
}
